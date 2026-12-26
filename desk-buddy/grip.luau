--!nonstrict
-- An invisible layer the size of its body, which pet.luau keeps right over it. It is the only part
-- of the plugin that takes the pointer, so everything around the pet stays clickable.
--
-- Dragging uses ui.pixelStream, the one control that reports a press, the movement and the release.
-- It pins positions to its own edges, so the control is made larger than the screen and centred
-- here: the hand can go anywhere without reaching them. Without its companion process (no Python,
-- say) a plain button takes its place.

local Pen = require("./lib/pen.luau")
local Settings = require("./lib/settings.luau")

local PLUGIN = "itsdevmacb/desk-buddy"
local UI_SCALE = tonumber(noctalia.getSetting("accessibility.ui_scale")) or 1

-- Moving less than this between press and release is a tap.
local SLOP = 5
-- Rubbing it: this many changes of direction within this time.
local STROKES, STROKE_MS, STROKE_MIN = 5, 1800, 6

-- The size of this layer and the side of the control, in pixels.
local width, height, field = 0, 0, 0

-- Takes the measures of the pet and of the screen. Says whether they are any different.
local function measure()
  local before, longest = field, 1920
  for _, output in noctalia.outputs() do
    if output.name == layer.outputName() then
      longest = math.max(output.width, output.height)
    end
  end
  local unit = Pen.unitFor(Settings.get("size"))
  width, height = Pen.BODY.w * unit, Pen.BODY.h * unit
  -- Enough to reach any corner of the screen from any other.
  field = longest * 2 + width * 2
  return field ~= before
end

local press = nil
local rub = { x = 0, way = 0, turns = {} }

local function send(event)
  noctalia.state.set("hand", event)
end

-- From a "0.0000".."1.0000" position on the control to pixels from the corner of this surface.
local function toPixels(px, py)
  return (tonumber(px) or 0) * field - (field - width) / 2, (tonumber(py) or 0) * field - (field - height) / 2
end

-- Strokes: the pointer going back and forth over it without pressing.
local function feel(x, now)
  if math.abs(x - rub.x) < STROKE_MIN then
    return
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
    send({ phase = "stroke", t = now })
  end
end

function onDown(px, py)
  local x, y = toPixels(px, py)
  press = { x = x, y = y, t = noctalia.nowMs(), isDrag = false }
  send({ phase = "down", t = press.t })
end

function onMove(px, py)
  local x, y = toPixels(px, py)
  local now = noctalia.nowMs()
  if not press then
    return feel(x, now)
  end
  if not press.isDrag and math.max(math.abs(x - press.x), math.abs(y - press.y)) < SLOP then
    return
  end
  press.isDrag = true
  send({ phase = "drag", x = x, y = y, t = now, fromX = press.x, fromY = press.y, fromT = press.t })
end

function onUp()
  local wasDrag = press ~= nil and press.isDrag
  press = nil
  send({ phase = if wasDrag then "up" else "tap", t = noctalia.nowMs() })
end

function onCancel()
  press = nil
  send({ phase = "up", t = noctalia.nowMs() })
end

function onMenu()
  noctalia.togglePanel(PLUGIN .. ":panel")
end

function onTap()
  send({ phase = "tap", t = noctalia.nowMs() })
end

local function render(socket)
  if not socket then
    return layer.render(ui.button({
      key = "tap",
      width = width / UI_SCALE,
      height = height / UI_SCALE,
      opacity = 0,
      onClick = "onTap",
      onRightClick = "onMenu",
    }))
  end
  -- A control is cut down to the size of what it sits in, but a column with a size of its own is
  -- not. So: a column that pins the corner, one as large as the control, and the control.
  layer.render(ui.column({
    width = width / UI_SCALE,
    height = height / UI_SCALE,
    align = "start",
    justify = "start",
  }, {
    ui.column({
      width = field / UI_SCALE,
      height = field / UI_SCALE,
      translateX = (width - field) / 2 / UI_SCALE,
      translateY = (height - field) / 2 / UI_SCALE,
      opacity = 0,
    }, {
      ui.pixelStream({
        key = "hold",
        path = socket,
        width = field / UI_SCALE,
        height = field / UI_SCALE,
        onPointerDown = "onDown",
        onPointerMove = "onMove",
        onPointerUp = "onUp",
        onPointerCancel = "onCancel",
        onRightClick = "onMenu",
      }),
    }),
  }))
end

function onExit()
  if press then
    onCancel()
  end
end

-- Another screen or another size. Not in the middle of a drag, which it would cut short.
local function refit()
  if not press and measure() then
    render(noctalia.state.get("socket"))
  end
end

noctalia.setUpdateInterval(60000)
noctalia.state.watch("socket", render)
noctalia.state.watch("outputs", refit)
Settings.watch(refit)
refit()
