--!nonstrict
-- Becoming a newer version: finds out that there is one, offers it and, if you say yes, has Noctalia
-- bring it while the pet unpacks it. Then all the scripts start again with the new code, and whoever
-- wakes up there finds out that it has grown.
--
-- Only for a plugin that came from its git repository (see release.luau). From anywhere else it does
-- nothing at all. What it has to say goes through the shared state:
--   update   for the pet: { state, tag, at }, `state` being "offer", "updating", "updated" or "failed"
--   news     for the menu and the bar: { state, version, isPutOff }, "offer", "updating" or "failed"

local Release = require("./release.luau")
local Settings = require("./settings.luau")
local VERSION = require("./version.luau")

local Renewal = {}

local SECOND = 1000
-- The first time it lets the computer start in peace. Then it looks this often.
local FIRST, EVERY = 60 * SECOND, 60 * 60 * SECOND
-- It does not insist on the same version before this long.
local AGAIN = 24 * 60 * 60 * SECOND
-- For how many looks, one a second, the pet has to be seen in its box, and how long it is waited for: it
-- may be busy, or nowhere to be seen.
local SHOW, PATIENCE = 4, 15 * SECOND
-- Nothing says how an update went. If this one is still running after this long, it went wrong.
local CHANGEOVER = 90 * SECOND
-- The longest that Noctalia lets a command take.
local COMMAND_MS = 60 * SECOND
-- What the pet is told is news for this long. A pet that comes out later has nothing to make of it.
local STAYS = { offer = 60 * SECOND, updated = 20 * SECOND, failed = 60 * SECOND }

-- How long ago that was. If the clock has been set back, that does not leave it waiting for years.
local function since(at)
  return math.abs(noctalia.nowMs() - (tonumber(at) or 0))
end

local function readTable(path)
  local text = noctalia.readFile(path)
  local saved = text and noctalia.json.decode(text)
  return if type(saved) == "table" then saved else nil
end

local function writeTable(path, value)
  local text = noctalia.json.encode(value)
  if text then
    noctalia.writeFile(path, text)
  end
end

local function tellPet(state)
  local tag = noctalia.tr("tag." .. state, { version = VERSION })
  noctalia.state.set("update", { state = state, tag = tag, at = noctalia.nowMs() })
end

local function tellMenu(state, version)
  noctalia.state.set("news", { state = state, version = version })
end

local function clear(key)
  if noctalia.state.get(key) ~= nil then
    noctalia.state.set(key, nil)
  end
end

-- A notice with a yes and a no, where Noctalia has buttons for them. The answer goes to `onAnswer`.
-- Where it has not, it says where to find them.
local function ask(title, body, yes)
  if not noctalia.openPath then
    -- They came along with this function.
    return noctalia.notify(title, `{body} {noctalia.tr("update.how")}`)
  end
  noctalia.notify(title, body, {
    actions = {
      { id = "yes", label = noctalia.tr(yes) },
      { id = "no", label = noctalia.tr("update.later") },
    },
    onAction = "onAnswer",
  })
end

local function say(key, version)
  noctalia.notify(noctalia.tr("name"), noctalia.tr(key, { version = version }))
end

function Renewal.new()
  local renewal = {}
  local dir = noctalia.pluginDataDir() or ""
  local memoryPath, notePath = dir .. "/version.json", dir .. "/update.json"
  -- Which one ran the last time, which one it has told you about and when: { ran, told, toldAt }.
  local memory = readTable(memoryPath) or {}
  -- The one it is putting on, since when, and since when Noctalia is at it: { to, at, sentAt }.
  local note = nil
  local source = Release.sourceOf(noctalia.pluginDir(), noctalia.getSetting("plugins"))
  local born, seen = noctalia.nowMs(), 0
  local isLooking, isOrdered = false, false

  local function remember(changes)
    memory = {
      ran = VERSION,
      told = changes.told or memory.told,
      toldAt = changes.toldAt or memory.toldAt,
    }
    writeTable(memoryPath, memory)
  end

  local function jot(newNote)
    note = newNote
    if note then
      writeTable(notePath, note)
    elseif noctalia.readFile(notePath) then
      noctalia.removeFile(notePath)
    end
  end

  -- ── Offering it ────────────────────────────────────────────────────────────

  local function newsOfMenu()
    local news = noctalia.state.get("news")
    return if type(news) == "table" then news else nil
  end

  -- Once a day for each version, with the pet holding a present and a notice.
  local function mindOffer()
    local news = newsOfMenu()
    if not news or (memory.told == news.version and since(memory.toldAt) < AGAIN) then
      return
    end
    remember({ told = news.version, toldAt = noctalia.nowMs() })
    tellMenu("offer", news.version)
    tellPet("offer")
    if not noctalia.state.get("editing") then
      -- With the menu open it is right there.
      ask(noctalia.tr("update.offer", { version = news.version }), noctalia.tr("update.promise"), "update.now")
    end
  end

  -- What there is at the other end. Without a connection it happens every hour: only if you have asked
  -- is it worth saying.
  local function hear(result)
    local wasOrdered = isOrdered
    isLooking, isOrdered = false, false
    noctalia.state.set("lookedAt", noctalia.nowMs())
    if note then
      return
    end
    local found = if result and result.ok and result.status == 200 then Release.read(result.body) else nil
    local isNews = found ~= nil and Release.isNewer(found.version, VERSION)
    local isFit = isNews and found.api <= Release.apiOf(noctalia)
    if isFit then
      local known = newsOfMenu()
      if not known or known.version ~= found.version then
        tellMenu("offer", found.version)
      end
      return if wasOrdered then renewal.accept() else nil
    end
    if found then
      clear("news")
    end
    if wasOrdered then
      say(if not found then "update.unknown" elseif isNews then "update.needs" else "update.none")
    end
  end

  local function look()
    if isLooking then
      return
    end
    isLooking = true
    if not noctalia.http({ url = Release.ADDRESS, follow_redirects = true }, hear) then
      hear(nil)
    end
  end

  local function mindNews()
    if Settings.get("check_updates") == false then
      return clear("news")
    end
    local lookedAt = noctalia.state.get("lookedAt")
    if since(born) >= FIRST and (lookedAt == nil or since(lookedAt) >= EVERY) then
      look()
    end
    mindOffer()
  end

  -- ── Bringing it ────────────────────────────────────────────────────────────

  -- It did not work out: this one goes on, and it can be tried again.
  local function fallBack()
    tellMenu("failed", note.to)
    jot(nil)
    tellPet("failed")
    ask(noctalia.tr("update.failed"), noctalia.tr("update.stays", { version = VERSION }), "update.again")
  end

  local function send()
    jot({ to = note.to, at = note.at, sentAt = noctalia.nowMs() })
    local isSent = noctalia.runAsync({ "noctalia", "msg", "plugins", "update", source }, function(result)
      if note and result.exitCode ~= 0 then
        fallBack()
      end
    end, COMMAND_MS)
    if not isSent then
      fallBack()
    end
  end

  local function bring()
    if note.sentAt then
      if since(note.sentAt) > CHANGEOVER then
        noctalia.log(`version {note.to} never took the place of this one`)
        fallBack()
      end
      return
    end
    seen += if noctalia.state.get("doing") == "unwrap" then 1 else 0
    local isInSight = noctalia.state.get("shown") ~= false
    if not isInSight or seen >= SHOW or since(note.at) > PATIENCE then
      send()
    end
  end

  -- You have said yes. If nobody knows yet whether there is anything new, it looks first.
  function renewal.accept()
    if not source then
      noctalia.log("it was not added from its git repository, so it cannot update itself")
      return
    end
    if note then
      return
    end
    local news = newsOfMenu()
    if not news then
      isOrdered = true
      return look()
    end
    seen = 0
    jot({ to = news.version, at = noctalia.nowMs() })
    tellMenu("updating", news.version)
    tellPet("updating")
  end

  -- Not now: the menu and the bar keep quiet about it until it is offered again.
  function renewal.putOff()
    local news = newsOfMenu()
    if news and not note then
      noctalia.state.set("news", { state = news.state, version = news.version, isPutOff = true })
    end
  end

  -- Saving the settings starts everything again: not in the middle of this.
  function renewal.isBusy()
    return note ~= nil
  end

  -- ── Life ───────────────────────────────────────────────────────────────────

  -- The first thing: is this one newer than the last one that ran? Noctalia may also have brought it
  -- by itself: then the pet comes out of the box all the same, but you were not waiting for any news.
  local function wakeUp()
    if not source then
      clear("news")
      return clear("update")
    end
    local before, left = memory.ran, readTable(notePath)
    if before ~= VERSION then
      remember({})
    end
    local news = newsOfMenu()
    if news and not Release.isNewer(news.version, VERSION) then
      clear("news")
    end
    if Release.isNewer(VERSION, before) then
      jot(nil)
      tellPet("updated")
      return if left then say("update.fresh", VERSION) else nil
    end
    local told = noctalia.state.get("update")
    local isUnderWay = type(told) == "table" and told.state == "updating"
    if left and isUnderWay and Release.isVersion(left.to) then
      -- A change of settings has started this again halfway.
      note = left
    elseif left then
      -- Noctalia was closed halfway. It will be offered again.
      jot(nil)
    end
  end

  -- Every second.
  function renewal.tick()
    if not source then
      return
    end
    local told = noctalia.state.get("update")
    if type(told) == "table" and STAYS[told.state] and since(told.at) > STAYS[told.state] then
      clear("update")
    end
    if note then
      bring()
    else
      mindNews()
    end
  end

  wakeUp()
  return renewal
end

return Renewal
