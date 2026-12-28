--!nonstrict
-- Its face on the bar. Click for the panel, right click to send it away or call it back. When there
-- is a new version it has a tiny present by its head.
--
-- It also lends the pet its ears: Noctalia only hands the audio spectrum to bar widgets, so this is
-- where the beat of the music is found. Only the loudness of the bass is looked at.

local Art = require("./lib/art.luau")

local PLUGIN = "itsdevmacb/desk-buddy"
local INKS = Art.inksFor(noctalia.state.get("coat"))
-- One pixel of the drawing, in bar pixels.
local DOT = 2

local FACES = {
  awake = {
    "..oooooooo..", "..okooooko..", "oooooooooooo", "oooooooooooo", "..oooooooo..", "..o.o..o.o..",
  },
  asleep = {
    "............", "..oooooooo..", "..oooooooo..", "..kkooookk..", "oooooooooooo", "oooooooooooo",
  },
  dancing = {
    ".kkkkkkkkkk.", ".rokooookor.", "oroooooooorr", "..oooooooooo", "..oooooooo..", "..o.o..o.o..",
  },
}

-- The present, bow and box: what goes at the end of the first lines of any face.
local PRESENT = { "y", "b" }

-- ── Face ─────────────────────────────────────────────────────────────────────

-- A line of the drawing: one box for every run of the same ink.
local function line(row)
  local boxes, at = {}, 1
  while at <= #row do
    local ink = row:sub(at, at)
    local stop = at
    while stop < #row and row:sub(stop + 1, stop + 1) == ink do
      stop += 1
    end
    table.insert(boxes, ui.box({
      width = (stop - at + 1) * DOT,
      height = DOT,
      radius = 0,
      fill = INKS[ink] or INKS.o,
      opacity = if ink == "." then 0 else 1,
    }))
    at = stop + 1
  end
  return ui.row({ gap = 0 }, boxes)
end

-- The version that is on offer, unless you have left it for later.
local function newVersion()
  local news = noctalia.state.get("news")
  return if type(news) == "table" and not news.isPutOff then news.version else nil
end

local function tooltip(isShown, version)
  if version then
    return noctalia.tr("update.offer", { version = version })
  end
  return noctalia.tr(if isShown then "widget.shown" else "widget.hidden")
end

local drawn = nil

local function render()
  local isShown = noctalia.state.get("shown") ~= false
  local doing = noctalia.state.get("doing")
  local face = if doing == "sleep" then "asleep" elseif doing == "dance" then "dancing" else "awake"
  local version = newVersion()
  local look = `{face} {isShown} {version}`
  if look == drawn then
    return
  end
  drawn = look
  local rows = {}
  for i, row in FACES[face] do
    local present = if version then PRESENT[i] else nil
    rows[i] = line(if present then row:sub(1, -2) .. present else row)
  end
  barWidget.render(ui.column({ gap = 0, align = "center", opacity = if isShown then 1 else 0.35 }, rows))
  barWidget.setTooltip(tooltip(isShown, version))
end

function onClick()
  noctalia.togglePanel(PLUGIN .. ":panel")
end

function onRightClick()
  noctalia.state.set("order", { event = "toggle", at = noctalia.nowMs() })
end

-- ── Beat ─────────────────────────────────────────────────────────────────────

-- A hit is the bass standing out this much from its recent average.
local BASS_BANDS = 4
local PUNCH, FLOOR = 1.3, 0.06
local MIN_GAP_MS = 280
-- With several bars there are several of these; the others let the one that is listening keep time.
local KEEPER_MS = 2000

-- Noctalia reads this one too: with it off the spectrum is not even computed for this widget.
local IS_LISTENING = noctalia.getConfig("audio_spectrum") ~= false
local id = barWidget.outputName() or "bar"
local average, hitAt = 0, 0

local function bassOf(values)
  local sum, count = 0, 0
  for value in values:gmatch("[^,]+") do
    sum += tonumber(value) or 0
    count += 1
    if count == BASS_BANDS then
      break
    end
  end
  return if count > 0 then sum / count else 0
end

function onAudioSpectrum(values)
  if not IS_LISTENING or noctalia.state.get("media") ~= "music" then
    return
  end
  local bass = bassOf(values)
  average += (bass - average) * 0.05
  local now = noctalia.nowMs()
  if bass < average * PUNCH + FLOOR or now - hitAt < MIN_GAP_MS then
    return
  end
  hitAt = now
  local last = noctalia.state.get("beat")
  if last and last.by ~= id and now - last.at < KEEPER_MS then
    return
  end
  noctalia.state.set("beat", { by = id, at = now })
end

noctalia.setUpdateInterval(60000)
noctalia.state.watch("doing", render)
noctalia.state.watch("shown", render)
noctalia.state.watch("news", render)
noctalia.state.watch("coat", function(coat)
  INKS = Art.inksFor(coat)
  drawn = nil
  render()
end)
render()
