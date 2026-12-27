--!nonstrict
-- Its senses. Runs for as long as the plugin is enabled, watches what goes on and publishes it for
-- the pet: what is playing, whether you are away, how the computer is doing and what Claude Code or
-- another coding agent is up to. It also shows and hides the pet, saves what is changed in the panel
-- and takes orders over IPC. A change of the configuration starts it again, and so does a new version:
-- that is why there is no onConfigChanged here, which would leave the old code running.

local Art = require("./lib/art.luau")
local Media = require("./lib/media.luau")
local Pen = require("./lib/pen.luau")
local Renewal = require("./lib/renewal.luau")
local Sessions = require("./lib/sessions.luau")
local Settings = require("./lib/settings.luau")

local PLUGIN = "itsdevmacb/desk-buddy"

local TICK_MS = 1000
-- How often each thing is looked at, in ticks.
local CPU_EVERY, BATTERY_EVERY, CLAUDE_EVERY, COAT_EVERY = 5, 5, 2, 5
-- The processor has to stay this busy for this many looks in a row.
local HOT_PERCENT, HOT_LOOKS = 85, 3
local WEAK_PERCENT = 15
-- An agent that says nothing for this long is taken for gone.
local AGENT_SILENCE_MS = 15 * 60 * 1000
local AGENT_STATES = { working = true, waiting = true, done = true, failed = true, idle = true }

-- The same news twice within this time comes from two places at once: a hook and the session file.
local ECHO_MS = 5000
-- Changes that do not make it into the configuration after this many times never will.
local SAVE_TRIES = 3
-- Saving starts the pet again, so it waits until it is back on its feet, but no more than this.
local PATIENCE_TICKS = 25
-- The title of a song or a video can be anything a web page wants. More than this does not fit.
local TITLE_BYTES = 160

local function set(key, value)
  if noctalia.state.get(key) ~= value then
    noctalia.state.set(key, value)
  end
end

-- ── What you want from it, kept across restarts ──────────────────────────────

local wishes = { shown = true, quiet = false }
local wishesPath = (noctalia.pluginDataDir() or "") .. "/wishes.json"

local function readWishes()
  local text = noctalia.readFile(wishesPath)
  local saved = text and noctalia.json.decode(text)
  if type(saved) == "table" then
    wishes = { shown = saved.shown ~= false, quiet = saved.quiet == true }
  end
end

local function isConnected(name)
  for _, output in noctalia.outputs() do
    if output.name == name then
      return true
    end
  end
  return false
end

-- The monitor you chose, or the one it is on already, or the one you are looking at.
local function chooseOutput()
  for _, name in { Settings.get("monitor") or "", noctalia.state.get("home") or "" } do
    if isConnected(name) then
      return name
    end
  end
  return noctalia.focusedOutputName()
end

local function showLayers()
  local output = chooseOutput()
  -- The top layer sits under fullscreen windows, so by default it never covers a film or a game.
  local level = if Settings.get("above_fullscreen") then "overlay" else "top"
  local unit = Pen.unitFor(Settings.get("size"))
  for id, size in { pet = Pen.SHEET, grip = Pen.BODY } do
    noctalia.layer.configure(id, {
      layer = level,
      output = output or "focused",
      width = size.w * unit,
      height = size.h * unit,
    })
    noctalia.layer.show(id)
  end
  set("home", output)
end

local function wish(changes)
  local before = wishes
  wishes = { shown = before.shown, quiet = before.quiet }
  for key, value in changes do
    wishes[key] = value
  end
  local text = noctalia.json.encode(wishes)
  if text then
    noctalia.writeFile(wishesPath, text)
  end
  set("quiet", wishes.quiet)
  set("shown", wishes.shown)
  if changes.shown then
    showLayers()
  end
end

-- ── Senses ───────────────────────────────────────────────────────────────────

local function listen()
  local player = noctalia.mediaPlayer()
  local kind = Media.kindOf(player)
  set("media", kind)
  set("title", if kind and player then Media.shortened(player.title or "", TITLE_BYTES) else "")
end

local hotLooks = 0

local function feelHeat()
  local stats = noctalia.systemStats()
  local isBusy = stats ~= nil and stats.cpu.usagePercent >= HOT_PERCENT
  hotLooks = if isBusy then hotLooks + 1 else 0
  set("hot", hotLooks >= HOT_LOOKS)
end

-- A coat in a colour of the theme changes along with it.
local function checkCoat()
  set("coat", Art.inksFor(Settings.get("coat"), noctalia.getColor).o)
end

local function ask(name)
  noctalia.state.set("ask", { name = name, at = noctalia.nowMs() })
end

local wasDraining = nil

local function feelBattery()
  local isWeak, isDraining, hasBattery = false, false, false
  for _, name in noctalia.listDir("/sys/class/power_supply") or {} do
    if name:match("^BAT") then
      local path = "/sys/class/power_supply/" .. name
      local level = tonumber((noctalia.readFile(path .. "/capacity")))
      local status = noctalia.readFile(path .. "/status") or ""
      local drains = status:match("Discharging") ~= nil
      hasBattery = true
      isDraining = isDraining or drains
      isWeak = isWeak or (level ~= nil and level <= WEAK_PERCENT and drains)
    end
  end
  set("weak", isWeak)
  if hasBattery and wasDraining and not isDraining and not wishes.quiet then
    -- Somebody has just plugged the computer in.
    ask("charge")
  end
  wasDraining = isDraining
end

-- ── Your coding agent ────────────────────────────────────────────────────────

-- `seconds` is how long the work took, when it is known.
local function hearAgent(state, seconds)
  if not AGENT_STATES[state] then
    noctalia.log("unknown agent state: " .. tostring(state))
    return
  end
  local now, last = noctalia.nowMs(), noctalia.state.get("agent")
  if type(last) == "table" and last.state == state and now - (last.at or 0) < ECHO_MS then
    return
  end
  noctalia.state.set("agent", { state = state, at = now, seconds = seconds })
end

local function isFollowingClaude()
  return Settings.get("follow_claude") ~= false
end

local claude = Sessions.newWatcher(noctalia.state.get("claude"))
local claudeDir = (noctalia.getenv("CLAUDE_CONFIG_DIR") or (noctalia.getenv("HOME") or "") .. "/.claude") .. "/sessions"

-- Claude Code keeps a little file per running session, which says whether it is busy, waiting for
-- you or idle. Nothing else is read there, and nothing is written.
local function followClaude()
  local states = {}
  for _, name in noctalia.listDir(claudeDir) or {} do
    local pid = name:match("^(%d+)%.json$")
    local text = pid and noctalia.readFile(claudeDir .. "/" .. name)
    local session = text and noctalia.json.decode(text)
    local state = Sessions.stateOf(session)
    if state and Sessions.isSameProcess(session, noctalia.readFile("/proc/" .. pid .. "/stat")) then
      table.insert(states, state)
    end
  end
  local news = claude.look(states, noctalia.nowMs())
  noctalia.state.set("claude", claude.memory())
  if news then
    hearAgent(news.state, news.seconds)
  end
end

-- Told to stop following it in the middle of something, it drops it.
local function checkClaude()
  if not isFollowingClaude() and claude.memory().state ~= "idle" then
    claude = Sessions.newWatcher()
    noctalia.state.set("claude", nil)
    hearAgent("idle")
  end
end

local function forgetAgent()
  local agent = noctalia.state.get("agent")
  if type(agent) ~= "table" or agent.state == "idle" then
    return
  end
  if isFollowingClaude() and agent.state == claude.memory().state then
    -- It is not silent: it is still at it.
    return
  end
  if noctalia.nowMs() - (agent.at or 0) > AGENT_SILENCE_MS then
    hearAgent("idle")
  end
end

-- ── Companion process ────────────────────────────────────────────────────────

local function quoted(text)
  return "'" .. text:gsub("'", "'\\''") .. "'"
end

-- Says it once, not every time a setting brings this service back up.
local function warn(key)
  if noctalia.state.get("warned") ~= key then
    noctalia.state.set("warned", key)
    noctalia.notifyError(noctalia.tr("name"), noctalia.tr(key))
  end
end

-- The one that is running: { path, countsKeys }.
local companion = nil

local function onLine(line)
  local amount = line:match("^k (%d+)$")
  if amount and companion.countsKeys then
    noctalia.state.set("keys", { n = tonumber(amount), at = noctalia.nowMs() })
  elseif line == "ready" then
    set("socket", companion.path)
  elseif line == "denied" then
    warn("errors.keyboard")
  end
end

-- One per session, in case the same user runs two.
local function socketPath()
  local home = noctalia.getenv("XDG_RUNTIME_DIR") or noctalia.pluginDataDir()
  local display = (noctalia.getenv("WAYLAND_DISPLAY") or "0"):match("[^/]*$")
  return if home then `{home}/desk-buddy-{display}.sock` else nil
end

-- Starts a companion. The one before it, if there is one, leaves by itself when this one shows up.
local function startCompanion(countsKeys)
  local path, dir = socketPath(), noctalia.pluginDir()
  local this = { path = path, countsKeys = countsKeys }
  companion = this
  -- Until it is ready, or if it never is, the pet makes do with clicks.
  set("socket", nil)
  if not path or not dir or not noctalia.commandExists("python3") then
    if countsKeys then
      warn("errors.python")
    end
    return
  end
  local command = `exec python3 -I {quoted(dir .. "/helper/senses.py")} --socket {quoted(path)}`
  noctalia.runStream(command .. (if countsKeys then " --typing" else ""), function(line)
    if companion == this then
      onLine(line)
    end
  end)
end

-- It looks at the keyboard only while it is allowed to and has a use for it: neither hidden nor
-- told to sleep.
local function mindCompanion()
  local isAllowed = Settings.get("watch_typing") == true
  local countsKeys = isAllowed and wishes.shown and not wishes.quiet
  if not isAllowed then
    -- Turning it on again is asking for another try.
    set("warned", nil)
  end
  if companion == nil or companion.countsKeys ~= countsKeys then
    startCompanion(countsKeys)
  end
end

-- ── Whether you are away ─────────────────────────────────────────────────────

local idleWatch = { minutes = nil, id = nil }

local function mindIdle()
  local minutes = tonumber(Settings.get("sleep_after")) or 5
  if minutes == idleWatch.minutes then
    return
  end
  if idleWatch.id then
    noctalia.idle.unwatch(idleWatch.id)
  end
  -- The watch starts from scratch: had you been away, it would not hear you come back.
  set("away", false)
  idleWatch = {
    minutes = minutes,
    id = noctalia.idle.watch(minutes * 60, function(isAway)
      set("away", isAway)
    end),
  }
end

-- ── New versions ─────────────────────────────────────────────────────────────

local renewal = Renewal.new()

-- What you say to one of its notices.
function onAnswer(id)
  if id == "yes" then
    renewal.accept()
  end
end

-- You have touched the present: what is in it is in the panel.
noctalia.state.watch("wants", function(wanted)
  if type(wanted) == "table" and wanted.name == "panel" and not noctalia.state.get("editing") then
    noctalia.togglePanel(PLUGIN .. ":panel")
  end
end)

-- ── Saving what was changed in the panel ─────────────────────────────────────

-- The settings window waits until everything is saved: it does not refresh what it shows.
local function openSettingsIfAsked()
  if noctalia.state.get("wantsSettings") then
    noctalia.state.set("wantsSettings", nil)
    noctalia.openSettings()
  end
end

local function giveUpSaving()
  noctalia.state.set("saving", nil)
  Settings.forgetDraft()
  noctalia.notifyError(noctalia.tr("name"), noctalia.tr("errors.save"))
  openSettingsIfAsked()
end

-- The changes as a table in TOML, where a string goes between quotes, like in JSON.
local function tomlOf(changes)
  local parts = {}
  for key, value in changes do
    table.insert(parts, `{key} = {if type(value) == "string" then noctalia.json.encode(value) else tostring(value)}`)
  end
  table.sort(parts)
  return `\{ {table.concat(parts, ", ")} }`
end

-- Whether the command that saves is still running.
local isSaving = false

-- Saves all the changes in one go, through the same door as those of the settings window. That
-- starts this service again, which finds nothing left to save.
local function save()
  if isSaving then
    return
  end
  local changes = Settings.settle()
  if changes == nil then
    set("saving", nil)
    return openSettingsIfAsked()
  end
  local text, last = tomlOf(changes), noctalia.state.get("saving")
  local tries = if type(last) == "table" and last.text == text then last.tries + 1 else 1
  if tries > SAVE_TRIES then
    return giveUpSaving()
  end
  noctalia.state.set("saving", { text = text, tries = tries })
  isSaving = noctalia.runAsync({ "noctalia", "msg", "config-set", `plugin_settings."{PLUGIN}"`, text }, function(result)
    isSaving = false
    if result.exitCode ~= 0 then
      giveUpSaving()
    end
  end)
  if not isSaving then
    giveUpSaving()
  end
end

-- Not while the panel is open: it would close at once. Nor while it is still closing, nor in the
-- middle of a trip, which would be cut short, nor while it puts on a new version.
local closedTicks = 0

noctalia.state.watch("editing", function()
  closedTicks = 0
end)

local function saveInPeace()
  closedTicks = if noctalia.state.get("editing") then 0 else closedTicks + 1
  local isPeaceful = not noctalia.state.get("travels") or closedTicks > PATIENCE_TICKS
  if closedTicks > 1 and isPeaceful and not renewal.isBusy() then
    save()
  end
end

-- ── Orders ───────────────────────────────────────────────────────────────────

local ORDERS = {}

function ORDERS.show()
  wish({ shown = true })
end

function ORDERS.hide()
  wish({ shown = false })
end

function ORDERS.toggle()
  wish({ shown = not wishes.shown })
end

function ORDERS.quiet(value)
  wish({ quiet = if value == "on" then true elseif value == "off" then false else not wishes.quiet })
end

function ORDERS.trick(name)
  ask(name)
end

function ORDERS.agent(state)
  hearAgent(state)
end

function ORDERS.settings()
  noctalia.state.set("wantsSettings", true)
  save()
end

function ORDERS.update()
  renewal.accept()
end

function ORDERS.later()
  renewal.putOff()
end

local function obey(event, payload)
  local order = ORDERS[event]
  if order then
    order(payload)
  else
    noctalia.log("unknown order: " .. tostring(event))
  end
end

function onIpc(event, payload)
  obey(event, payload)
end

-- The panel and the bar widget ask through the shared state.
noctalia.state.watch("order", function(order)
  if type(order) == "table" then
    obey(order.event, order.payload)
  end
end)

-- ── Life ─────────────────────────────────────────────────────────────────────

local ticks = 0

function update()
  ticks += 1
  mindCompanion()
  saveInPeace()
  renewal.tick()
  listen()
  forgetAgent()
  if isFollowingClaude() and ticks % CLAUDE_EVERY == 0 then
    followClaude()
  end
  if ticks % CPU_EVERY == 0 then
    feelHeat()
  end
  if ticks % BATTERY_EVERY == 1 then
    feelBattery()
  end
  if ticks % COAT_EVERY == 1 then
    checkCoat()
  end
end

function onOutputsChanged()
  noctalia.state.set("outputs", noctalia.nowMs())
  if not wishes.shown then
    return
  end
  local home, wanted = noctalia.state.get("home"), Settings.get("monitor") or ""
  if isConnected(home) and (home == wanted or not isConnected(wanted)) then
    return
  end
  -- Its monitor is gone, or the one it belongs to is back: it moves.
  noctalia.layer.hide("pet")
  noctalia.layer.hide("grip")
  showLayers()
end

function onResume()
  -- Waking the computer up wakes it up too.
  set("away", false)
  noctalia.state.set("outputs", noctalia.nowMs())
end

Settings.watch(function()
  checkCoat()
  checkClaude()
  mindIdle()
  if wishes.shown then
    showLayers()
  end
end)
readWishes()
checkCoat()
checkClaude()
set("quiet", wishes.quiet)
set("shown", wishes.shown)
if wishes.shown then
  showLayers()
end
mindIdle()
noctalia.setUpdateInterval(TICK_MS)
if not noctalia.state.get("editing") and not renewal.isBusy() then
  -- Back because of a change that has just been saved.
  save()
end
