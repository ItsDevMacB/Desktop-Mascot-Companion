--!nonstrict
-- What the scripts of the plugin find in Noctalia, for them to run here just as they are. Only what
-- pet.luau uses. `native` comes from script.rs.

local native = ...

local state, watchers = {}, {}
local loaded = {}
local config, output, place = {}, nil, nil
local interval, isFast, isShown = 83, false, true
local at = { pet = { left = 0, top = 0 }, grip = { left = 0, top = 0 } }
local picture = nil

-- ── Drawings: rectangles packed as x, y, w, h (i16), colour and opacity (u32) ─

local colors = {}

local function colorOf(fill, fade)
  local rgb = colors[fill]
  if not rgb then
    rgb = tonumber(fill:sub(2, 7), 16) or 0
    colors[fill] = rgb
  end
  return rgb + math.floor((fade or 1) * 255 + 0.5) * 0x1000000
end

local function pack(rects, scale)
  local bytes = buffer.create(#rects * 12)
  local function put(offset, value)
    buffer.writei16(bytes, offset, math.clamp((value * scale + 0.5) // 1, -32768, 32767))
  end
  for i, r in rects do
    local o = (i - 1) * 12
    put(o, r.x)
    put(o + 2, r.y)
    put(o + 4, r.x + r.w)
    put(o + 6, r.y + r.h)
    buffer.writeu32(bytes, o + 8, colorOf(r.fill, r.fade))
  end
  return bytes
end

-- Takes the place of lib/boxes.luau, which makes Noctalia controls.
loaded.boxes = {
  maker = function(options)
    return function(rects)
      return rects, options.scale or 1
    end
  end,
  column = function(_, _, rects, scale)
    return pack(rects, scale)
  end,
}

function require(path)
  local name = path:match("([%w_]+)%.luau$")
  if loaded[name] == nil then
    loaded[name] = native.load(name)()
  end
  return loaded[name]
end

-- ── noctalia, layer ──────────────────────────────────────────────────────────

local function setState(key, value)
  if key == "wants" then
    return native.openMenu()
  end
  state[key] = value
  for _, fn in watchers[key] or {} do
    fn(value)
  end
end

noctalia = {
  nowMs = native.nowMs,
  log = native.log,
  getConfig = function(key) return config[key] end,
  getColor = function() return nil end,
  -- The taskbar passes for the only bar there is.
  getSetting = function(key)
    if key == "bar.order" then
      return { "taskbar" }
    elseif key == "bar.taskbar" then
      return { position = "bottom", thickness = output.taskbar }
    end
    return nil
  end,
  outputs = function() return { output } end,
  setUpdateInterval = function(ms) interval = ms end,
  pluginDataDir = function() return "" end,
  readFile = function() return place end,
  writeFile = function(_, value)
    place = value
    native.remember(value.x, value.y)
  end,
  -- The only thing that is written goes to the settings file, which is not the business of a script.
  json = { encode = function(value) return value end, decode = function(value) return value end },
  state = {
    get = function(key) return state[key] end,
    set = setState,
    watch = function(key, fn)
      watchers[key] = watchers[key] or {}
      table.insert(watchers[key], fn)
    end,
  },
  layer = {
    hide = function() isShown = false end,
    configure = function(id, options) at[id] = options.margins end,
  },
}

layer = {
  outputName = function() return output.name end,
  setNeedsFrameTick = function(needs) isFast = needs end,
  render = function(drawing) picture = drawing end,
}

-- ── What the program calls ───────────────────────────────────────────────────

local Media = require("./lib/media.luau")
local Pen = require("./lib/pen.luau")

local program = {}
-- What the hand is holding: see further down.
local press = nil

program.set = setState

function program.configure(newConfig, newOutput, newPlace)
  config, output = newConfig, newOutput
  place = newPlace or place
end

function program.reconfigured()
  if onConfigChanged then
    onConfigChanged()
  end
end

function program.moved()
  setState("outputs", native.nowMs())
end

-- Leaves everything ready for the script of the pet to start again in another output, right where the
-- hand has let go of it. (left, top) is its corner as seen from this one, and `ratio` how much larger
-- the numbers get there.
function program.carry(newOutput, left, top, ratio)
  onExit()
  local last = state.last
  last.x = math.clamp((last.x - left) * ratio, 0, math.max(0, newOutput.width - Pen.BODY.w * last.unit))
  last.y = (last.y - top) * ratio
  last.vx, last.vy, last.ground = (last.vx or 0) * ratio, (last.vy or 0) * ratio, nil
  output, place, press, watchers = newOutput, nil, nil, {}
end

-- "music" or "video". What is already known for sure goes first.
function program.kindOf(it)
  return it.kind
    or Media.kindOf({
      status = "Playing", identity = it.app, title = it.title, artists = { it.artist }, album = it.album, url = it.url,
    })
end

-- Lives a little and tells what came out of it.
function program.step(isFrame)
  if isFrame then
    onFrameTick()
  elseif update then
    update()
  end
  local drawing = picture
  picture = nil
  return interval, isFast, isShown, at.pet.left, at.pet.top, at.grip.left, at.grip.top, drawing, state.doing
end

-- ── The hand: the same rules as in grip.luau ─────────────────────────────────

local SLOP = 5
local STROKES, STROKE_MS, STROKE_MIN = 5, 1800, 6
local rub = { x = 0, way = 0, turns = {} }

local function send(event)
  setState("hand", event)
  return true
end

local function feel(x, now)
  if math.abs(x - rub.x) < STROKE_MIN then
    return false
  end
  local way = if x > rub.x then 1 else -1
  if way ~= rub.way then
    local turns = { now }
    for _, t in rub.turns do
      if now - t < STROKE_MS then
        table.insert(turns, t)
      end
    end
    rub.turns = turns
  end
  rub.x, rub.way = x, way
  if #rub.turns >= STROKES then
    rub.turns = {}
    return send({ phase = "stroke", t = now })
  end
  return false
end

-- Each of these says whether the pet has felt anything.
function program.down(x, y)
  press = { x = x, y = y, t = native.nowMs(), isDrag = false }
  return send({ phase = "down", t = press.t })
end

function program.move(x, y)
  local now = native.nowMs()
  if not press then
    return feel(x, now)
  end
  if not press.isDrag and math.max(math.abs(x - press.x), math.abs(y - press.y)) < SLOP then
    return false
  end
  press.isDrag = true
  return send({ phase = "drag", x = x, y = y, t = now, fromX = press.x, fromY = press.y, fromT = press.t })
end

function program.up()
  if not press then
    return false
  end
  local wasDrag = press.isDrag
  press = nil
  return send({ phase = if wasDrag then "up" else "tap", t = native.nowMs() })
end

-- ── Drawings for the menu ────────────────────────────────────────────────────

local Acts = require("./lib/acts.luau")
local Art = require("./lib/art.luau")
local Brain = require("./lib/brain.luau")
local Wardrobe = require("./lib/wardrobe.luau")

local function cropped(rects, left, top, width, height)
  local kept = {}
  for _, r in rects do
    local x0, y0 = math.max(r.x, left), math.max(r.y, top)
    local x1, y1 = math.min(r.x + r.w, left + width), math.min(r.y + r.h, top + height)
    if x1 > x0 and y1 > y0 then
      table.insert(kept, { x = x0 - left, y = y0 - top, w = x1 - x0, h = y1 - y0, fill = r.fill, fade = r.fade })
    end
  end
  return kept
end

-- The pet at frame `frame` of an act, or half way through it, in a box of that size with its feet
-- on the lower edge. Nothing for a trip, which has no drawing of its own.
function program.act(name, frame, unit, width, height)
  local act = Brain.find(name) or (if frame then Acts.stand else nil)
  if not act then
    return nil
  end
  local pen = Pen.new(unit, Art.inksFor(config.coat))
  local length = if act.frames == math.huge then 1e9 else act.frames
  act.draw(pen, if frame then frame % length else math.min(length // 2, 40), {
    look = { 0, 0 },
    beat = if name == "dance" then (frame or 0) / 6.4 else nil,
    taps = (frame or 0) // 3,
    tapAge = (frame or 0) % 3,
    sparks = {},
    heat = 0,
    wears = { hat = config.hat, glasses = config.glasses },
  })
  local left = (Pen.SHEET.x + Pen.BODY.w / 2) * unit - width / 2 + (if frame then 0 else 7 * unit)
  local top = (Pen.SHEET.y + Pen.BODY.h) * unit - height
  return pack(cropped(pen.rects, left // 1, top // 1, width, height), 1)
end

function program.portrait(kind, name, unit)
  local rects, width, height = Wardrobe.portrait(kind, name, Art.inksFor(config.coat), unit)
  return pack(rects, 1), width, height
end

function program.names()
  return Wardrobe.HATS, Wardrobe.GLASSES
end

function program.isKnown(name)
  return Brain.find(name) ~= nil or table.find(require("./lib/trips.luau").NAMES, name) ~= nil
end

return program
