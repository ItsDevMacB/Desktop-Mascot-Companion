--!nonstrict
-- The remote control: a little stage with the pet doing what it is doing, and three tabs under it.
-- Play has its tricks, its jobs and its trips; Look, what it wears; Habits, how it behaves.
--
-- What is changed here shows at once and is saved when the panel closes (see lib/settings.luau).

local Acts = require("./lib/acts.luau")
local Art = require("./lib/art.luau")
local Boxes = require("./lib/boxes.luau")
local Brain = require("./lib/brain.luau")
local Pen = require("./lib/pen.luau")
local Settings = require("./lib/settings.luau")
local VERSION = require("./lib/version.luau")
local Wardrobe = require("./lib/wardrobe.luau")

local FRAME_MS = 1000 / Acts.FPS

local STAGE_UNIT, STAGE_H = 2, 116
-- Room under its feet.
local STAGE_FLOOR = 6
local PER_ROW, GAP, CELL_H = 8, 5, 34
-- The three tabs take up the same room, so the buttons do not move from under the pointer.
local BODY_H = 404
-- The portraits in the wardrobe: pixels per unit, and the height of their tiles.
local PORTRAIT_UNIT, HAT_H, GLASSES_H = 2, 54, 40

local TABS = { { "play", "device-gamepad-2" }, { "look", "shirt" }, { "habits", "adjustments" } }

-- { name, glyph }, as the pet knows them (see lib/acts.luau, lib/jobs.luau and lib/trips.luau).
local TRICKS = {
  { "wave", "hand-stop" }, { "love", "heart" }, { "leap", "arrow-big-up" }, { "stretch", "stretching" },
  { "code", "device-laptop" }, { "paint", "palette" }, { "coffee", "coffee" }, { "fish", "fish" },
  { "butterfly", "butterfly" }, { "sun", "sunglasses" }, { "stars", "telescope" }, { "cheer", "confetti" },
  { "gloom", "cloud-rain" }, { "startle", "alert-circle" }, { "dizzy", "spiral" }, { "charge", "plug" },
}
local JOBS = {
  { "cook", "chef-hat" }, { "brew", "flask" }, { "jam", "guitar-pick" }, { "forge", "hammer" },
  { "conjure", "wand" }, { "sprout", "plant-2" }, { "hatch", "egg" }, { "levitate", "yoga" },
}
local TRIPS = {
  { "stroll", "walk" }, { "run", "run" }, { "flip", "rotate-360" }, { "skate", "skateboard" },
  { "balloon", "balloon" }, { "umbrella", "umbrella" }, { "cape", "shield-star" }, { "climb", "stairs-up" },
  { "chase", "bug" }, { "bounce", "ball-tennis" }, { "peek", "eye" }, { "parachute", "parachute" },
  { "saucer", "ufo" }, { "meteor", "meteor" }, { "jetpack", "rocket" }, { "plane", "plane" },
}

local SIZES = { "small", "medium", "large", "huge" }
local PACES = { "minimal", "low", "medium", "high" }
local COATS = { "#d97757", "#5b9bd5", "#5fb89a", "#9d84e0", "#e0a83e", "#de7f9f", "#8089a0" }
local SWITCHES = { "roams", "walls", "falls", "follow_claude", "captions", "watch_typing", "above_fullscreen" }
local NAPS = { 1, 5, 15, 30 }
local FLOOR_STEP, FLOOR_MIN, FLOOR_MAX = 2, -200, 600

local frame = 0
local tr = noctalia.tr

local function order(event, payload)
  noctalia.state.set("order", { event = event, payload = payload, at = noctalia.nowMs() })
end

-- ── Settings ─────────────────────────────────────────────────────────────────

local setting = Settings.get

local render

local function change(key, value)
  Settings.change(key, value)
  render()
end

-- ── Stage ────────────────────────────────────────────────────────────────────

local function wears()
  return { hat = setting("hat"), glasses = setting("glasses") }
end

local function inks()
  return Art.inksFor(setting("coat"), noctalia.getColor)
end

-- How far down the sheet goes for its feet to stand on the floor of the stage.
local STAGE_DOWN = STAGE_H - STAGE_FLOOR - (Pen.SHEET.y + Pen.BODY.h) * STAGE_UNIT
local toStage = Boxes.maker({ down = STAGE_DOWN })

local function stage(doing, isShown)
  local act = Brain.find(doing) or Acts.stand
  local pen = Pen.new(STAGE_UNIT, inks())
  act.draw(pen, if act.frames == math.huge then frame else frame % act.frames, {
    look = { 0, 0 },
    beat = if doing == "dance" then frame / 6.4 else nil,
    taps = frame // 3,
    tapAge = frame % 3,
    sparks = {},
    heat = 0,
    wears = wears(),
  })
  return ui.column({
    height = STAGE_H,
    align = "center",
    clip = true,
    radius = 12,
    fill = "surface_container_high",
    opacity = if isShown then 1 else 0.4,
  }, {
    Boxes.column(Pen.SHEET.w * STAGE_UNIT, STAGE_H, toStage(pen.rects)),
  })
end

local function statusText(doing, isShown)
  if not isShown then
    return tr("panel.away")
  end
  local title = noctalia.state.get("title") or ""
  local text = tr("doing." .. doing)
  return if (doing == "dance" or doing == "watch") and title ~= "" then text .. " · " .. title else text
end

-- ── Pieces ───────────────────────────────────────────────────────────────────

local function section(text, children)
  table.insert(children, 1, ui.label({ text = text, fontSize = 12, color = "on_surface_variant" }))
  return ui.column({ gap = GAP }, children)
end

-- Lays cells out in rows of `perRow`, all of them as wide as each other.
local function rowsOf(cells, perRow)
  local rows = {}
  for start = 1, #cells, perRow do
    table.insert(rows, ui.row({ gap = GAP }, table.move(cells, start, start + perRow - 1, 1, {})))
  end
  return rows
end

local function grid(items)
  local cells = {}
  for i, item in items do
    local name, glyph = item[1], item[2]
    cells[i] = ui.button({
      key = name,
      glyph = glyph,
      glyphSize = 17,
      height = CELL_H,
      tooltip = tr("doing." .. name),
      variant = "secondary",
      flexGrow = 1,
      onClick = function()
        order("trick", name)
      end,
    })
  end
  return rowsOf(cells, PER_ROW)
end

-- One of several, as a row of buttons.
local function choice(key, values, labelOf)
  local current = setting(key)
  local cells = {}
  for i, value in values do
    cells[i] = ui.button({
      key = key .. value,
      text = labelOf(value),
      fontSize = 12,
      height = CELL_H,
      variant = if value == current then "primary" else "secondary",
      flexGrow = 1,
      onClick = function()
        change(key, value)
      end,
    })
  end
  return ui.row({ gap = GAP }, cells)
end

-- Something to choose by its looks. `it` has: key, height, isChosen, tooltip, onClick, justify.
local function tile(it, child)
  return ui.column({
    key = it.key,
    height = it.height or CELL_H,
    flexGrow = 1,
    align = "center",
    justify = it.justify or "center",
    radius = 8,
    fill = "surface_container_high",
    border = if it.isChosen then "primary" else "surface_container_high",
    borderWidth = 2,
    tooltip = it.tooltip,
    onClick = it.onClick,
  }, { child })
end

local function switch(label, tooltip, value, onChange)
  return ui.row({ key = label, align = "center", justify = "space_between", tooltip = tooltip }, {
    ui.label({ text = label, flexGrow = 1 }),
    ui.toggle({
      checked = value,
      onChange = function(now)
        onChange(now == "true")
      end,
    }),
  })
end

-- ── Tabs ─────────────────────────────────────────────────────────────────────

local BODY = {}

local function surprise()
  local lists = { TRICKS, JOBS, TRIPS }
  local list = lists[math.random(#lists)]
  order("trick", list[math.random(#list)][1])
end

function BODY.play(isShown)
  return {
    section(tr("panel.tricks"), grid(TRICKS)),
    section(tr("panel.jobs"), grid(JOBS)),
    section(tr("panel.trips"), grid(TRIPS)),
    ui.button({ key = "surprise", text = tr("panel.surprise"), glyph = "dice-5", variant = "secondary", onClick = surprise }),
    switch(tr("panel.show"), nil, isShown, function(value)
      order(if value then "show" else "hide")
    end),
    switch(tr("panel.quiet"), nil, noctalia.state.get("quiet") == true, function(value)
      order("quiet", if value then "on" else "off")
    end),
  }
end

-- Its portraits with each thing on. They are only drawn again for another coat.
local portraits, portraitsCoat = {}, nil

local function portrait(kind, name, coat)
  if coat.o ~= portraitsCoat then
    portraits, portraitsCoat = {}, coat.o
  end
  local id = kind .. name
  if not portraits[id] then
    local rects, width, height = Wardrobe.portrait(kind, name, coat, PORTRAIT_UNIT)
    portraits[id] = Boxes.column(width, height, Boxes.maker({})(rects))
  end
  return portraits[id]
end

local function wardrobe(kind, names, height, perRow)
  local current = if table.find(names, setting(kind)) then setting(kind) else "none"
  local coat = inks()
  local cells = {}
  for i, name in { "none", table.unpack(names) } do
    cells[i] = tile({
      key = kind .. name,
      height = height,
      justify = "end",
      isChosen = name == current,
      tooltip = tr(`settings.{kind}.{name}`),
      onClick = function()
        change(kind, name)
      end,
    }, portrait(kind, name, coat))
  end
  return rowsOf(cells, perRow)
end

local function pickCoat()
  noctalia.openColorPicker(inks().o, function(color)
    if color then
      change("coat", string.lower(color:sub(1, 7)))
    end
  end)
end

local function coats()
  local current = string.lower(tostring(setting("coat")))
  local cells = {}
  for i, color in COATS do
    cells[i] = tile({
      key = color,
      isChosen = current == color,
      tooltip = color,
      onClick = function()
        change("coat", color)
      end,
    }, ui.box({ width = 18, height = 18, radius = 9, fill = color }))
  end
  local isOther = not table.find(COATS, current)
  table.insert(cells, tile(
    { key = "custom", isChosen = isOther, tooltip = tr("panel.custom"), onClick = pickCoat },
    ui.glyph({ name = "color-picker", size = 16, color = "on_surface_variant" })
  ))
  return ui.row({ gap = GAP }, cells)
end

function BODY.look()
  return {
    section(tr("settings.size.label"), {
      choice("size", SIZES, function(value) return tr("settings.size." .. value) end),
    }),
    section(tr("settings.coat.label"), { coats() }),
    section(tr("settings.hat.label"), wardrobe("hat", Wardrobe.HATS, HAT_H, 4)),
    section(tr("settings.glasses.label"), wardrobe("glasses", Wardrobe.GLASSES, GLASSES_H, 3)),
  }
end

local function floorStepper()
  local height = tonumber(setting("floor_offset")) or 0
  local function step(by)
    return function()
      change("floor_offset", math.clamp((tonumber(setting("floor_offset")) or 0) + by, FLOOR_MIN, FLOOR_MAX))
    end
  end
  local function button(glyph, label, by)
    return ui.button({ glyph = glyph, tooltip = tr(label), controlSize = "sm", variant = "secondary", onClick = step(by) })
  end
  return ui.row({ align = "center", gap = GAP, tooltip = tr("settings.floor_offset.description") }, {
    ui.label({ text = tr("settings.floor_offset.label"), flexGrow = 1 }),
    button("minus", "panel.lower", -FLOOR_STEP),
    ui.column({ minWidth = 34, align = "center" }, { ui.label({ text = tostring(height) }) }),
    button("plus", "panel.higher", FLOOR_STEP),
  })
end

function BODY.habits()
  local rows = {
    section(tr("settings.pace.label"), {
      choice("pace", PACES, function(value) return tr("settings.pace." .. value) end),
    }),
  }
  for _, key in SWITCHES do
    table.insert(rows, switch(tr(`settings.{key}.label`), tr(`settings.{key}.description`), setting(key) == true, function(value)
      change(key, value)
    end))
  end
  table.insert(rows, floorStepper())
  table.insert(rows, section(tr("panel.sleep"), {
    choice("sleep_after", NAPS, function(value) return tr("panel.minutes", { count = value }) end),
  }))
  return rows
end

-- ── Put together ─────────────────────────────────────────────────────────────

local function header()
  return ui.row({ align = "center" }, {
    ui.label({ text = tr("name"), fontSize = 16, fontWeight = "bold", flexGrow = 1 }),
    ui.button({
      glyph = "settings",
      variant = "ghost",
      controlSize = "sm",
      tooltip = tr("panel.settings"),
      onClick = "onSettings",
    }),
  })
end

-- What there is to say of a new version, by its state. `about` is given the one that is running, and
-- without `yes` there is nothing to choose.
local CARDS = {
  offer = { title = "update.offer", about = "update.promise", yes = "update.now" },
  updating = { title = "update.bringing", about = "update.patience" },
  failed = { title = "update.failed", about = "update.stays", yes = "update.again" },
}

local function answer(event, label, variant)
  return ui.button({
    key = event,
    text = tr(label),
    height = CELL_H,
    variant = variant,
    flexGrow = 1,
    onClick = function()
      order(event)
    end,
  })
end

-- Goes at the top while there is a new version, unless you have left it for later.
local function card()
  local news = noctalia.state.get("news")
  local words = if news and not news.isPutOff then CARDS[news.state] else nil
  if not words then
    return nil
  end
  local lines = {
    ui.label({ text = tr(words.title, { version = news.version }), fontWeight = "bold", maxLines = 1 }),
    ui.label({ text = tr(words.about, { version = VERSION }), fontSize = 12, color = "on_surface_variant", maxLines = 2 }),
  }
  if words.yes then
    table.insert(lines, ui.row({ gap = GAP }, {
      answer("update", words.yes, "primary"),
      answer("later", "update.later", "secondary"),
    }))
  end
  return ui.column({ key = "news", gap = 6, padding = 10, radius = 12, fill = "surface_container_high" }, lines)
end

local function tabs(current)
  local cells = {}
  for i, it in TABS do
    local name, glyph = it[1], it[2]
    cells[i] = ui.button({
      key = "tab" .. name,
      text = tr("panel." .. name),
      glyph = glyph,
      controlSize = "sm",
      variant = if name == current then "primary" else "ghost",
      flexGrow = 1,
      onClick = function()
        noctalia.state.set("tab", name)
        render()
      end,
    })
  end
  return ui.row({ gap = GAP }, cells)
end

function render()
  local isShown = noctalia.state.get("shown") ~= false
  local doing = noctalia.state.get("doing") or "stand"
  local tab = noctalia.state.get("tab") or TABS[1][1]
  local parts = {
    header(),
    stage(doing, isShown),
    ui.label({ text = statusText(doing, isShown), maxLines = 1, textAlign = "center" }),
    tabs(tab),
    ui.column({ key = tab, gap = 10, minHeight = BODY_H }, BODY[tab](isShown)),
  }
  local news = card()
  if news then
    table.insert(parts, 2, news)
  end
  panel.render(ui.column({ gap = 10, padding = 4 }, parts))
end

function onSettings()
  noctalia.state.set("editing", false)
  order("settings")
  panel.close()
end

-- ── Life ─────────────────────────────────────────────────────────────────────

local elapsed = 0

function onOpen()
  frame, elapsed = 0, 0
  noctalia.state.set("editing", true)
  panel.setNeedsFrameTick(true)
  render()
end

function onClose()
  noctalia.state.set("editing", false)
  panel.setNeedsFrameTick(false)
end

function onExit()
  noctalia.state.set("editing", false)
end

-- Panels only get the frames of the display, many more than the drawing has.
function onFrameTick(deltaMs)
  elapsed += tonumber(deltaMs) or 0
  if elapsed < FRAME_MS then
    return
  end
  elapsed %= FRAME_MS
  frame += 1
  render()
end

noctalia.state.watch("doing", function()
  frame = 0
end)
