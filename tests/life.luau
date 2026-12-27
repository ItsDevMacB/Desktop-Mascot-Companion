--!nonstrict
-- The whole plugin, living in a make-believe Noctalia (see world.luau).

local Brain, Pen, Trips
local UNIT = 3

local passed, failed = 0, 0
local function test(name, fn)
  local ok, err = xpcall(fn, function(e) return tostring(e) .. "\n" .. debug.traceback() end)
  if ok then
    passed += 1
  else
    failed += 1
    print("FAIL  " .. name .. "\n      " .. tostring(err))
  end
end
local function eq(actual, expected, what)
  if actual ~= expected then
    error(`{what or "value"}: expected {tostring(expected)}, got {tostring(actual)}`, 2)
  end
end

local SETTINGS = {
  size = "medium", coat = "#d97757", hat = "none", glasses = "none", pace = "minimal", roams = false,
  walls = false, falls = true, watch_typing = true, follow_claude = true, captions = true,
  sleep_after = 5, above_fullscreen = false, monitor = "", floor_offset = 0, audio_spectrum = true,
}

-- The boxes a drawing is made of, which come in columns.
local function boxesOf(tree)
  local boxes = {}
  for _, column in tree.children do
    table.move(column.children, 1, #column.children, #boxes + 1, boxes)
  end
  return boxes
end

-- Everything it draws has to be solid and on whole pixels, or a compositor that blurs what is
-- behind a layer would show a pale edge around it.
local function checkPicture(world, name, tree)
  if name ~= "pet" then
    return
  end
  local isTinted = world.doing() == "watch" or world.state.media == "video"
  local stacked = 0
  for _, box in boxesOf(tree) do
    local p = box.props
    assert(p.fill, "no ink")
    assert(p.opacity == 1 or isTinted, "see-through while " .. tostring(world.doing()))
    assert(p.width > 0 and p.height > 0, "nothing to see")
    assert(p.width % 1 == 0 and p.height % 1 == 0 and p.translateX % 1 == 0, "between pixels")
    assert((p.translateY + stacked) % 1 == 0, "between pixels")
    stacked += p.height
  end
end

local function newWorld(changes)
  local settings = table.clone(SETTINGS)
  for key, value in changes or {} do
    settings[key] = value
  end
  local world = World.new(settings)
  world.onRender = function(name, tree)
    checkPicture(world, name, tree)
  end
  for _, name in { "service", "panel", "widget" } do
    world.start(name)
  end
  world.wait(0.05)
  return world
end

local function bodyAt(world)
  local at, unit = world.layers.pet.margins, world.layers.pet.width / Pen.SHEET.w
  return at.left + Pen.SHEET.x * unit, at.top + Pen.SHEET.y * unit, unit
end

local function assertOnScreen(world)
  local x, y, unit = bodyAt(world)
  local screen = world.outputs[1]
  assert(x >= -1 and x + Pen.BODY.w * unit <= screen.width + 1, "off the sides at " .. x)
  assert(y >= -1 and y + Pen.BODY.h * unit <= screen.height + 1, "over or under the screen at " .. y)
end

-- Waits until it stands on the floor with nothing to do.
local function settle(world, seconds)
  local isStanding = world.wait(seconds or 60, function()
    local pet = world.entries.pet
    return pet ~= nil and world.doing() == "stand"
  end)
  assert(isStanding, "still " .. tostring(world.doing()) .. " after a while")
  assertOnScreen(world)
end

local function settledWorld(changes)
  local world = newWorld(changes)
  settle(world)
  return world
end

local function waitFor(world, name, seconds)
  assert(world.wait(seconds, function() return world.doing() == name end), `no {name}: {tostring(world.doing())}`)
end

local function order(world, event, payload)
  world.tell("order", { event = event, payload = payload, at = world.now })
end

local function hand(world, phase, more)
  local event = more or {}
  event.phase, event.t = phase, world.now
  world.tell("hand", event)
  world.wait(0.016)
end

-- Grabs it by the middle and swings it, `vx` and `vy` in pixels per second. The pointer stays on the
-- screen, and what it says of itself is measured from the corner of the grip.
local function swing(world, vx, vy)
  local grip, screen = world.layers.grip.margins, world.outputs[1]
  local x, y = 50, 30
  local from = { x = x, y = y, t = world.now }
  hand(world, "down")
  for _ = 1, 10 do
    x = math.clamp(x + vx * 0.016, -grip.left, screen.width - 1 - grip.left)
    y = math.clamp(y + vy * 0.016, -grip.top, screen.height - 1 - grip.top)
    hand(world, "drag", { x = x, y = y, fromX = from.x, fromY = from.y, fromT = from.t })
  end
end

local function throw(world, vx, vy)
  if world.entries.grip and world.layers.grip.margins then
    swing(world, vx, vy)
    hand(world, "up")
  end
end

-- Picks it up, takes it somewhere else and holds it still there.
local function hold(world, dx, dy)
  local x, y = 50, 30
  local from = { x = x, y = y, t = world.now }
  hand(world, "down")
  for i = 1, 60 do
    local done = math.min(1, i / 30)
    hand(world, "drag", { x = x + dx * done, y = y + dy * done, fromX = from.x, fromY = from.y, fromT = from.t })
  end
end

-- The same, and lets go of it.
local function carry(world, dx, dy)
  hold(world, dx, dy)
  hand(world, "up")
end

local function press(world, node)
  local props = node.props
  if props.onClick then
    local fn = if type(props.onClick) == "string" then world.entries.panel.env[props.onClick] else props.onClick
    fn()
  elseif props.onChange then
    props.onChange(tostring(not props.checked))
  end
end

-- Clicks on some buttons of the panel, given by tab and key.
local function choose(world, tab, keys)
  if not world.isPanelOpen then
    world.openPanel()
  end
  press(world, world.find("panel", "tab" .. tab))
  for _, key in keys do
    press(world, world.find("panel", key))
  end
end

local SAVING = 5

-- Noctalia ends and starts again: only the files are left.
local function reboot(world)
  for name in table.clone(world.entries) do
    world.stop(name)
  end
  world.state = {}
  world.layers = { pet = { isShown = false }, grip = { isShown = false } }
  for _, name in { "service", "panel", "widget" } do
    world.start(name)
  end
end

-- The same modules the pet uses.
local function moduleOf(world, name)
  return world.entries.pet.env.require(`./lib/{name}.luau`)
end

do
  local world = newWorld()
  Brain, Pen, Trips = moduleOf(world, "brain"), moduleOf(world, "pen"), moduleOf(world, "trips")
end

-- ── Tests ────────────────────────────────────────────────────────────────────

test("turns around with everything on without losing a piece", function()
  local world = settledWorld({ hat = "santa", glasses = "hearts" })
  local most = 0
  world.onRender = function(name, tree)
    if name == "pet" then
      most = math.max(most, #boxesOf(tree))
    end
  end
  for _, trip in { "saucer", "cape", "climb", "flip" } do
    order(world, "trick", trip)
    world.wait(0.2)
    settle(world)
  end
  assert(most > 256, `only {most} pieces, which proves nothing`)
end)

test("comes in, lands on the floor and takes its place", function()
  for _ = 1, 12 do
    local world = settledWorld()
    local _, y = bodyAt(world)
    eq(y, 1080 - Pen.BODY.h * UNIT, "floor")
    eq(world.layers.pet.isShown, true, "shown")
  end
end)

test("does every trick it is asked for and goes back to standing", function()
  local world = settledWorld({ hat = "santa", glasses = "shades" })
  for _, module in { "acts", "jobs" } do
    for name in moduleOf(world, module) do
      if Brain.find(name) and name ~= "stand" then
        order(world, "trick", name)
        waitFor(world, name, 1)
        settle(world)
      end
    end
  end
end)

test("goes on every trip it is asked for and comes back", function()
  local world = settledWorld()
  for _ = 1, 3 do
    for _, name in Trips.NAMES do
      order(world, "trick", name)
      assert(world.wait(1, function() return world.doing() ~= "stand" end), name .. " never starts")
      settle(world)
    end
  end
end)

test("asked for something while it walks, it stops and does it", function()
  local world = settledWorld()
  order(world, "trick", "stroll")
  waitFor(world, "strolling", 1)
  order(world, "trick", "cook")
  waitFor(world, "cook", 0.2)
end)

test("asked for something in the air, it does it once it lands", function()
  local world = settledWorld()
  order(world, "trick", "parachute")
  world.wait(1)
  order(world, "trick", "flip")
  waitFor(world, "flipping", 30)
  settle(world)
end)

test("an unknown trick is logged and changes nothing", function()
  local world = settledWorld()
  order(world, "trick", "homework")
  world.wait(0.5)
  eq(world.doing(), "stand")
  assert(table.concat(world.logs, "\n"):find("homework"), "not logged")
end)

test("with walls, however hard it is thrown it never leaves the screen", function()
  local world = settledWorld({ walls = true })
  for i = 1, 40 do
    local angle = math.random() * math.pi * 2
    local speed = 500 + i * 150
    throw(world, math.cos(angle) * speed, math.sin(angle) * speed)
    -- Let go half outside, it comes in first. From then on it stays in.
    assert(world.wait(1, function() return pcall(assertOnScreen, world) end), "stays outside")
    world.wait(20, function()
      assertOnScreen(world)
      return world.doing() == "stand"
    end)
    settle(world)
  end
end)

test("without walls it leaves through every side and comes back", function()
  local world = settledWorld()
  for _, way in { { 0, -6000 }, { 6000, -300 }, { -6000, -300 }, { 0, 6000 } } do
    throw(world, way[1], way[2])
    settle(world)
  end
end)

test("sent away it leaves for good, and comes back when called", function()
  local world = settledWorld()
  order(world, "hide")
  assert(world.wait(20, function() return not world.entries.pet end), "never leaves")
  eq(world.entries.grip, nil, "grip")
  order(world, "show")
  world.wait(0.1)
  assert(world.entries.pet, "does not come back")
  settle(world)
end)

test("another size on its way out does not keep it on the screen", function()
  local world = settledWorld()
  order(world, "hide")
  world.wait(0.3)
  world.set({ size = "huge" })
  assert(world.wait(20, function() return not world.entries.pet end), "never leaves")
end)

test("another size finds it on the floor, wherever it was", function()
  local world = settledWorld()
  for i, size in { "small", "huge", "large", "medium" } do
    order(world, "trick", Trips.NAMES[i * 3])
    world.wait(1)
    world.set({ size = size })
    settle(world)
    local _, y, unit = bodyAt(world)
    eq(y, 1080 - Pen.BODY.h * unit, size)
  end
end)

test("the livelier it is told to be, the more it does", function()
  local before = -1
  for _, pace in { "minimal", "low", "medium", "high" } do
    local world = settledWorld({ pace = pace, roams = true })
    local count, last = 0, nil
    world.wait(900, function()
      if world.doing() ~= last then
        last = world.doing()
        count += if last ~= "stand" then 1 else 0
      end
      return false
    end)
    assert(count > before, `{pace}: {count} things, no more than {before}`)
    before = count
  end
end)

-- ── Claude Code ──────────────────────────────────────────────────────────────

local function session(world, pid, status, born)
  world.files[`/home/me/.claude/sessions/{pid}.json`] =
    world.json.encode({ pid = pid, procStart = "777", kind = "interactive", status = status })
  world.files[`/proc/{pid}/stat`] = `{pid} (claude) S {string.rep("0 ", 18)}{born or 777} 0 0`
end

test("works while Claude Code does, asks for you when it waits and cheers at the end", function()
  local world = settledWorld()
  local jobs = moduleOf(world, "jobs")
  local seen = {}
  session(world, 41, "busy")
  world.wait(140, function()
    seen[world.doing()] = true
    return false
  end)
  local kinds = 0
  for _, name in jobs.NAMES do
    kinds += if seen[name] then 1 else 0
  end
  assert(kinds >= 2, "hardly does any work")
  session(world, 41, "waiting")
  waitFor(world, "sign", 12)
  session(world, 41, "busy")
  world.wait(20)
  session(world, 41, "idle")
  waitFor(world, "cheer", 12)
  assert(world.state.agent.seconds >= 100, "forgets how long it took")
  settle(world)
end)

test("a file left behind by a session that is gone means nothing", function()
  local world = settledWorld()
  session(world, 42, "busy", 999)
  world.wait(20)
  eq(world.state.agent, nil)
end)

test("told not to follow Claude Code, it stops working at once", function()
  local world = settledWorld()
  session(world, 43, "busy")
  world.wait(6)
  eq(world.state.agent.state, "working")
  world.set({ follow_claude = false })
  world.wait(3)
  eq(world.state.agent.state, "idle")
end)

test("a service that starts again in the middle of the work still sees its end", function()
  local world = settledWorld()
  session(world, 44, "busy")
  world.wait(30)
  world.set({ floor_offset = 4 })
  world.wait(6)
  eq(world.state.agent.state, "working")
  session(world, 44, "idle")
  waitFor(world, "cheer", 12)
end)

-- ── The rest of its senses ───────────────────────────────────────────────────

test("types with you, dances, watches videos and sleeps when you are gone", function()
  local world = settledWorld()
  local companion = world.entries.service.onLine
  companion("ready")
  for _ = 1, 30 do
    companion("k 2")
    world.wait(0.25)
  end
  eq(world.doing(), "typing")
  settle(world)
  world.media = { status = "Playing", identity = "Spotify", busName = "org.mpris.MediaPlayer2.spotify", title = "Song", album = "Record", artists = { "Somebody" }, url = "" }
  waitFor(world, "dance", 8)
  world.media = { status = "Playing", identity = "Mozilla Firefox", busName = "org.mpris.MediaPlayer2.firefox", title = "Film", album = "", artists = {}, url = "https://www.youtube.com/watch?v=x" }
  waitFor(world, "watch", 8)
  world.media = nil
  world.setAway(true)
  waitFor(world, "sleep", 8)
  world.setAway(false)
  settle(world)
end)

test("a settings change while it sleeps does not leave it asleep for good", function()
  local world = settledWorld()
  world.setAway(true)
  waitFor(world, "sleep", 8)
  -- The service starts again, and whoever watches from then on was not there when you left.
  world.set({ sleep_after = 15 })
  settle(world, 10)
end)

test("told to be quiet, it sleeps through everything", function()
  local world = settledWorld()
  order(world, "quiet", "on")
  waitFor(world, "sleep", 8)
  session(world, 45, "busy")
  world.wait(30, function()
    eq(world.doing(), "sleep")
    return false
  end)
  session(world, 45, "idle")
  world.wait(10)
  eq(world.doing(), "sleep")
  order(world, "quiet", "off")
  settle(world)
end)

-- What there is to know of a new version of itself.
local function tellUpdate(world, state, more)
  local news = more or {}
  news.state = state
  world.tell("update", news)
end

test("a new version comes down as a present, and it gets into the box to put it on", function()
  local world = settledWorld()
  tellUpdate(world, "offer", { tag = "NEW VERSION" })
  waitFor(world, "gift", 2)
  settle(world, 30)
  tellUpdate(world, "updating", { tag = "UNPACKING 0%", progress = 0 })
  waitFor(world, "unwrap", 2)
  for i = 1, 40 do
    tellUpdate(world, "updating", { tag = `UNPACKING {i * 2}%`, progress = i / 50 })
    world.wait(0.25)
    eq(world.doing(), "unwrap")
  end
end)

test("asleep because you said so, it wakes up to put on a new version, but not for the offer", function()
  local world = settledWorld()
  order(world, "quiet", "on")
  waitFor(world, "sleep", 8)
  tellUpdate(world, "offer", { tag = "NEW VERSION" })
  world.wait(5, function()
    eq(world.doing(), "sleep")
    return false
  end)
  tellUpdate(world, "updating", { tag = "UNPACKING" })
  waitFor(world, "unwrap", 3)
  tellUpdate(world, "failed")
  waitFor(world, "sleep", 8)
end)

test("a new version that does not arrive makes it sad, and that is all", function()
  local world = settledWorld()
  tellUpdate(world, "updating", { tag = "UNPACKING" })
  waitFor(world, "unwrap", 2)
  tellUpdate(world, "failed", { tag = "NEXT TIME" })
  waitFor(world, "gloom", 2)
  settle(world, 30)
end)

test("told to put it on in the middle of a trip, it does as soon as it lands", function()
  local world = settledWorld()
  order(world, "trick", "balloon")
  waitFor(world, "ballooning", 3)
  tellUpdate(world, "updating", { tag = "UNPACKING" })
  waitFor(world, "unwrap", 60)
end)

test("with the new version on, it comes out of the box where the old one got in", function()
  local world = settledWorld()
  local x, y = bodyAt(world)
  tellUpdate(world, "updating", { tag = "UNPACKING" })
  waitFor(world, "unwrap", 2)
  world.wait(2)
  local files = world.files
  reboot(world)
  assert(world.files == files, "the files are still there")
  world.state.update = { state = "updated", tag = "NOW ON 9.9.9" }
  waitFor(world, "reveal", 3)
  local newX, newY = bodyAt(world)
  assert(math.abs(newX - x) <= 1 and math.abs(newY - y) <= 1, `from {x}, {y} to {newX}, {newY}`)
  settle(world, 30)
end)

-- One with the plugin added from its git repository, in version 1.2.0, and `version` at the other end.
local function newGitWorld(version, more)
  local settings = table.clone(SETTINGS)
  settings.check_updates = true
  local world = World.new(settings)
  world.dir = "/state/plugins/materialized/buddy/desk-buddy"
  world.plugins = {
    source = {
      { name = "official", kind = "git", location = "https://github.com/noctalia-dev/official-plugins" },
      { name = "buddy", kind = "git", location = "https://github.com/ItsDevMacB/Desktop-Mascot-Companion.git" },
    },
  }
  world.version = "1.2.0"
  world.answer = { ok = true, status = 200, body = `id = "x"\nversion      = "{version}"\nplugin_api   = 52\n` }
  for key, value in more or {} do
    world[key] = value
  end
  for _, name in { "service", "panel", "widget" } do
    world.start(name)
  end
  settle(world)
  return world
end

local function updateState(world)
  return if world.state.update then world.state.update.state else nil
end

local function offeredWorld(version, more)
  local world = newGitWorld(version, more)
  assert(world.wait(70, function() return updateState(world) == "offer" end), "never offered")
  return world
end

local function answerNotice(world, id)
  local options = world.notice.options
  assert(options and options.onAction, "a notice without buttons")
  world.call("service", options.onAction, id, options.context)
end

-- Lets hours go by, of which it only lives the first seconds: the computer is asleep the rest.
local function sleepHours(world, hours)
  for _ = 1, hours do
    world.now += 60 * 60 * 1000
    world.wait(3)
  end
end

test("finds a new version a minute later, and offers it with a present, a notice and a card", function()
  local world = newGitWorld("1.3.0")
  eq(world.visits, 0, "visits before its time")
  assert(world.wait(70, function() return updateState(world) == "offer" end), "never offered")
  waitFor(world, "gift", 5)
  eq(world.state.update.tag, "tag.offer:1.2.0", "its sign")
  eq(world.notice.title, "update.offer:1.3.0")
  world.openPanel()
  assert(world.find("panel", "news"), "no card in the menu")
  local present = world.nodes("widget")
  local isMarked = false
  for _, node in present do
    isMarked = isMarked or node.props.fill == "#f5cd55"
  end
  assert(isMarked, "nothing in the bar")
end)

test("offers the same version once a day, and another one at once", function()
  local world = offeredWorld("1.3.0")
  settle(world, 60)
  sleepHours(world, 23)
  eq(#world.notices, 1, "notices the first day")
  eq(updateState(world), nil, "old news for the pet")
  assert(world.visits >= 23, "it stops looking")
  sleepHours(world, 1)
  waitFor(world, "gift", 60)
  eq(#world.notices, 2, "notices the next day")
  world.answer = { ok = true, status = 200, body = 'version = "1.10.0"\nplugin_api = 52\n' }
  sleepHours(world, 1)
  eq(world.notice.title, "update.offer:1.10.0")
  eq(#world.notices, 3)
end)

test("starting Noctalia again does not offer it twice the same day, but the menu still has it", function()
  local world = offeredWorld("1.3.0")
  reboot(world)
  settle(world)
  world.wait(100)
  eq(#world.notices, 1, "notices")
  eq(updateState(world), nil, "the pet")
  eq(world.state.news.version, "1.3.0")
end)

test("touching the present opens the menu, and touching it later does not", function()
  local world = offeredWorld("1.3.0")
  waitFor(world, "gift", 5)
  hand(world, "down")
  hand(world, "tap")
  world.wait(0.1)
  eq(world.isPanelOpen, true)
  world.closePanel()
  settle(world, 60)
  hand(world, "down")
  hand(world, "tap")
  world.wait(0.1)
  eq(world.isPanelOpen, false)
end)

test("told yes, it is seen in its box, gets the update and comes out where it was", function()
  local world = offeredWorld("1.3.0")
  settle(world, 60)
  local x, y = bodyAt(world)
  answerNotice(world, "yes")
  waitFor(world, "unwrap", 3)
  world.wait(2.5)
  eq(#world.updates, 0, "too early to be seen")
  world.wait(3)
  eq(table.concat(world.updates, " "), "buddy")
  assert(world.files["/data/update.json"], "no note")
  world.wait(3)
  eq(world.doing(), "unwrap")
  world.become("1.3.0")
  waitFor(world, "reveal", 2)
  eq(world.state.update.tag, "tag.updated:1.3.0", "its sign")
  local newX, newY = bodyAt(world)
  assert(math.abs(newX - x) <= 1 and math.abs(newY - y) <= 1, `from {x}, {y} to {newX}, {newY}`)
  eq(world.notice.body, "update.fresh:1.3.0")
  eq(world.files["/data/update.json"], nil, "the note")
  eq(world.state.news, nil, "the card")
  settle(world, 30)
end)

test("it comes out of the box only once, whatever starts it again", function()
  local world = offeredWorld("1.3.0")
  settle(world, 60)
  order(world, "update")
  world.wait(8)
  world.become("1.3.0")
  waitFor(world, "reveal", 2)
  settle(world, 30)
  for turn, hat in { "crown", "cap" } do
    world.set({ hat = hat })
    world.wait(8, function()
      assert(world.doing() ~= "reveal", `again, turn {turn}`)
      return false
    end)
  end
  reboot(world)
  world.wait(100, function()
    assert(world.doing() ~= "reveal", "again after starting Noctalia")
    return false
  end)
  eq(#world.notices, 2, "notices")
end)

test("a new version that never comes makes it sad after a while, and it can be tried again", function()
  local world = offeredWorld("1.3.0")
  settle(world, 60)
  answerNotice(world, "yes")
  world.wait(80)
  eq(world.doing(), "unwrap")
  waitFor(world, "gloom", 30)
  eq(world.notice.title, "update.failed")
  eq(world.notice.body, "update.stays:1.2.0")
  eq(world.files["/data/update.json"], nil, "the note")
  settle(world, 60)
  answerNotice(world, "yes")
  waitFor(world, "unwrap", 3)
  world.wait(8)
  eq(#world.updates, 2, "tries")
  world.become("1.3.0")
  waitFor(world, "reveal", 2)
end)

test("a command that cannot be run does not keep it in its box", function()
  local world = offeredWorld("1.3.0", { updateExit = 1 })
  settle(world, 60)
  order(world, "update")
  waitFor(world, "unwrap", 3)
  waitFor(world, "gloom", 10)
end)

test("a change of settings in the middle of it does not stop it", function()
  local world = offeredWorld("1.3.0")
  settle(world, 60)
  order(world, "update")
  world.wait(3)
  world.set({ hat = "crown" })
  world.wait(0.2)
  eq(world.doing(), "unwrap", "before asking for it")
  world.wait(8)
  eq(#world.updates, 1)
  world.set({ hat = "cap" })
  waitFor(world, "unwrap", 1)
  world.become("1.3.0")
  waitFor(world, "reveal", 2)
  eq(#world.updates, 1, "asked twice")
end)

test("what was changed in the menu waits for the new version to be saved", function()
  local world = offeredWorld("1.3.0")
  settle(world, 60)
  choose(world, "look", { "hatcrown" })
  press(world, world.find("panel", "update"))
  world.wait(1)
  world.closePanel()
  world.wait(10)
  eq(world.saves, 0, "saved in the middle")
  world.become("1.3.0")
  waitFor(world, "reveal", 2)
  world.wait(SAVING)
  eq(world.config.hat, "crown")
end)

test("Noctalia closed halfway leaves nothing behind", function()
  local world = offeredWorld("1.3.0")
  order(world, "update")
  world.wait(2)
  reboot(world)
  world.wait(0.1)
  eq(world.files["/data/update.json"], nil, "the note")
  settle(world)
  eq(#world.updates, 0)
end)

test("brought by Noctalia on its own, it comes out of the box all the same, without a notice", function()
  local world = newGitWorld("1.2.0")
  world.become("1.3.0")
  waitFor(world, "reveal", 10)
  eq(#world.notices, 0)
  settle(world, 30)
  world.become("1.2.0")
  world.wait(5, function()
    assert(world.doing() ~= "reveal", "for an older one")
    return false
  end)
end)

test("told not to look for new versions, it does not, unless you order it to update", function()
  local world = newGitWorld("1.3.0")
  world.set({ check_updates = false })
  sleepHours(world, 2)
  eq(world.visits, 0)
  order(world, "update")
  waitFor(world, "unwrap", 20)
  eq(world.visits, 1)
end)

test("turned off with something on offer, the menu forgets it", function()
  local world = offeredWorld("1.3.0")
  world.set({ check_updates = false })
  world.wait(2)
  eq(world.state.news, nil)
end)

test("left for later in the menu, it says nothing until the next day", function()
  local world = offeredWorld("1.3.0")
  settle(world, 60)
  world.openPanel()
  press(world, world.find("panel", "later"))
  world.wait(0.2)
  eq(world.find("panel", "news"), nil, "the card")
  world.closePanel()
  sleepHours(world, 20)
  eq(world.state.news.isPutOff, true)
  sleepHours(world, 5)
  eq(world.state.news.isPutOff, nil, "the next day")
end)

test("from a path, or from another repository, it never looks nor says anything", function()
  local path = { source = { { name = "buddy", kind = "path", location = "/x/Desktop-Mascot-Companion" } } }
  local other = { source = { { name = "buddy", kind = "git", location = "https://github.com/noctalia-dev/community-plugins" } } }
  for _, more in { { dir = "/x/desk-buddy" }, { plugins = path }, { plugins = other }, { plugins = "odd" } } do
    local world = newGitWorld("1.3.0", more)
    sleepHours(world, 2)
    order(world, "update")
    world.wait(5)
    eq(world.visits, 0, "visits")
    eq(#world.notices, 0, "notices")
    eq(world.state.news, nil, "the menu")
    eq(world.files["/data/version.json"], nil, "files")
    world.become("1.3.0")
    world.wait(5, function()
      assert(world.doing() ~= "reveal", "it comes out of a box")
      return false
    end)
  end
end)

test("an answer that makes no sense is no news", function()
  local function manifest(version, api)
    return { ok = true, status = 200, body = `version = "{version}"\nplugin_api = {api}\n` }
  end
  local good = manifest("1.3.0", 52)
  local answers = {
    { ok = true, status = 404, body = good.body },
    { ok = false, status = 0, body = good.body },
    { ok = true, status = 200, body = "<html>1.3.0</html>" },
    { ok = true, status = 200, body = good.body .. string.rep("#", 70000) },
    { ok = true, status = 200 },
    manifest("1.1.9", 52), manifest("1.2.0", 52), manifest("1.3.0-dev", 52), manifest("1.3", 52),
    manifest("1.3.0", 99), manifest("1.3.0", '"x"'),
  }
  for i, answer in answers do
    local world = newGitWorld("1.2.0", { answer = answer })
    world.wait(100)
    eq(world.visits, 1, `{i}: visits`)
    eq(world.state.news, nil, `{i}: the menu`)
    eq(#world.notices, 0, `{i}: notices`)
  end
end)

test("ordered to update with nothing new, it says why", function()
  local cases = {
    { "1.2.0", nil, "update.none" },
    { "1.3.0", { ok = false, status = 0, body = "" }, "update.unknown" },
    { "1.3.0", { ok = true, status = 200, body = 'version = "1.3.0"\nplugin_api = 99' }, "update.needs" },
  }
  for _, case in cases do
    local world = newGitWorld(case[1], { answer = case[2] })
    order(world, "update")
    world.wait(1)
    eq(world.notice.body, case[3])
    eq(world.doing(), "stand")
  end
end)

test("where notices have no buttons, it says where to find them", function()
  local world = offeredWorld("1.3.0", { hasButtons = false })
  eq(world.notice.options, nil)
  assert(world.notice.body:find("update.how", 1, true), world.notice.body)
end)

test("sent away, it gets the update without waiting for anybody to see it", function()
  local world = offeredWorld("1.3.0")
  order(world, "hide")
  assert(world.wait(60, function() return not world.entries.pet end), "never leaves")
  order(world, "update")
  world.wait(2.5)
  eq(#world.updates, 1)
end)

test("plugs itself in when the computer is plugged in", function()
  local world = newWorld()
  world.files["/sys/class/power_supply/BAT0"] = ""
  world.files["/sys/class/power_supply/BAT0/capacity"] = "60"
  world.files["/sys/class/power_supply/BAT0/status"] = "Discharging"
  settle(world)
  world.wait(8)
  world.files["/sys/class/power_supply/BAT0/status"] = "Charging"
  waitFor(world, "charge", 10)
end)

-- ── Panel and widget ─────────────────────────────────────────────────────────

test("every button of the panel does something, and nothing breaks", function()
  local world = settledWorld()
  world.openPanel()
  for _, tab in { "tabplay", "tablook", "tabhabits" } do
    press(world, world.find("panel", tab))
    world.wait(0.2)
    local count = 0
    for _, node in world.nodes("panel") do
      if (node.props.onClick or node.props.onChange) and not tostring(node.props.key):match("^tab") then
        press(world, node)
        world.wait(0.6)
        count += 1
      end
    end
    assert(count >= 10, `{tab} has only {count} buttons`)
  end
  eq(#world.logs, 0, "complaints: " .. table.concat(world.logs, "; "))
end)

local function isDrawnIn(world, color)
  for _, node in world.nodes("pet") do
    if node.props.fill == color then
      return true
    end
  end
  return false
end

test("what is chosen in the panel shows at once and is saved when it closes", function()
  local world = settledWorld()
  world.openPanel()
  for _, pace in { "minimal", "low", "high" } do
    choose(world, "habits", { "pace" .. pace })
    eq(world.find("panel", "pace" .. pace).props.variant, "primary", "shown")
  end
  choose(world, "look", { "hatcrown", "glasseshearts", "custom", "sizehuge" })
  world.wait(SAVING)
  eq(world.isPanelOpen, true, "still open")
  eq(world.saves, 0, "saved too early")
  eq(world.layers.pet.width, Pen.SHEET.w * 6, "its layer")
  eq(world.layers.grip.width, Pen.BODY.w * 6, "its grip")
  -- It takes the crown off for as long as something it does comes with another hat.
  assert(world.wait(30, function()
    return isDrawnIn(world, "#123456") and isDrawnIn(world, "#f5cd55")
  end), "nothing changes on the pet")
  world.closePanel()
  world.wait(SAVING)
  eq(world.saves, 1, "saves")
  eq(world.config.pace, "high")
  eq(world.config.hat, "crown")
  eq(world.config.glasses, "hearts")
  eq(world.config.coat, "#123456")
  eq(world.config.size, "huge")
  eq(world.state.draft, nil, "the draft")
  eq(#world.notices, 0, "notices")
end)

test("opened again before anything is saved, the panel stays open and the changes wait", function()
  local world = settledWorld()
  choose(world, "look", { "hatcrown", "glasseshearts", "custom", "sizehuge" })
  world.closePanel()
  world.wait(0.9)
  choose(world, "look", { "hatsanta" })
  world.wait(SAVING)
  eq(world.isPanelOpen, true, "still open")
  eq(world.saves, 0, "saved under the panel")
  world.closePanel()
  world.wait(SAVING)
  eq(world.saves, 1, "saves")
  eq(world.config.hat, "santa")
  eq(world.config.glasses, "hearts")
  eq(world.config.size, "huge")
  eq(world.state.draft, nil, "the draft")
end)

test("a trip is not cut short to save, however long the menu has been closed", function()
  local world = settledWorld()
  choose(world, "look", { "hatcrown" })
  order(world, "trick", "parachute")
  world.closePanel()
  waitFor(world, "parachuting", 15)
  world.wait(1)
  eq(world.doing(), "parachuting")
  eq(world.saves, 0, "saved on the way")
  settle(world)
  world.wait(SAVING)
  eq(world.saves, 1, "saves")
  eq(world.config.hat, "crown")
end)

test("a pet that never stops does not keep the changes from being saved", function()
  local world = settledWorld()
  choose(world, "look", { "hatcrown" })
  world.closePanel()
  assert(world.wait(60, function()
    if world.doing() == "stand" then
      order(world, "trick", "balloon")
    end
    return world.saves == 1
  end), "it waits forever")
  world.wait(0.1)
  eq(world.config.hat, "crown")
end)

test("a newer choice in the settings window wins over an older one in the panel", function()
  local world = settledWorld()
  choose(world, "look", { "hatcap", "sizehuge" })
  world.set({ hat = "crown" })
  world.wait(SAVING)
  eq(world.config.hat, "crown")
  eq(world.config.size, "huge", "the size, which nobody touched there,")
  eq(world.state.draft, nil, "the draft")
end)

test("the settings window opens with everything already in it", function()
  local world = settledWorld()
  choose(world, "look", { "hatcrown", "sizehuge" })
  world.call("panel", "onSettings")
  world.wait(0.5)
  eq(world.isPanelOpen, false)
  assert(world.settingsShown, "they do not open")
  eq(world.settingsShown.hat, "crown")
  eq(world.settingsShown.size, "huge")
end)

test("the settings window opens as well when there is nothing to save", function()
  local world = settledWorld()
  world.openPanel()
  world.call("panel", "onSettings")
  world.wait(0.5)
  assert(world.settingsShown, "they do not open")
end)

test("once saved, the settings window has the last word", function()
  local world = settledWorld()
  choose(world, "look", { "sizehuge" })
  world.closePanel()
  world.wait(SAVING)
  world.set({ size = "small" })
  world.wait(1)
  eq(world.layers.pet.width, Pen.SHEET.w * 2)
  settle(world)
end)

test("a panel that closes with nothing new saves nothing", function()
  local world = settledWorld()
  choose(world, "look", { "sizehuge", "sizemedium" })
  world.closePanel()
  world.wait(SAVING)
  eq(world.saves, 0)
  eq(world.state.draft, nil, "the draft")
end)

test("what cannot be saved is undone, and it says so", function()
  for _, trouble in { "isReadOnly", "isForgetful" } do
    local world = settledWorld()
    world[trouble] = true
    choose(world, "look", { "hatcrown", "sizehuge" })
    world.closePanel()
    world.wait(SAVING * 2)
    eq(#world.notices, 1, trouble)
    eq(world.settingsShown, nil, "its settings, which nobody asked for,")
    eq(world.notices[1], "errors.save")
    eq(world.state.draft, nil, "the draft")
    eq(world.layers.pet.width, Pen.SHEET.w * 3, "its size")
    settle(world)
  end
end)

-- Half of what the panel covers in the middle of the screen, where it opens.
local PANEL_HALF = 172

local function isCovered(world)
  local x, _, unit = bodyAt(world)
  local middle = world.outputs[1].width / 2
  return x + Pen.BODY.w * unit > middle - PANEL_HALF and x < middle + PANEL_HALF
end

local function worldWithPetAt(x, changes)
  local world = settledWorld(changes)
  world.stop("pet")
  world.state.last.x = x
  world.start("pet")
  settle(world)
  return world
end

test("comes out from behind the panel, and stays in sight while it is open", function()
  for _, x in { 800, 906, 1080 } do
    local world = worldWithPetAt(x, { roams = true, pace = "high" })
    eq(isCovered(world), true, "covered at the start")
    world.openPanel()
    assert(world.wait(4, function() return not isCovered(world) end), "still behind it")
    world.wait(2)
    world.wait(120, function()
      assert(not isCovered(world), "back behind it, " .. world.doing())
      return false
    end)
    choose(world, "look", { "sizehuge" })
    assert(world.wait(4, function() return not isCovered(world) end), "too big to hide, and hidden")
    assertOnScreen(world)
  end
end)

test("told to stay where it is, not even the panel moves it", function()
  local world = worldWithPetAt(906, { roams = false })
  local before = bodyAt(world)
  world.openPanel()
  world.wait(5)
  eq((bodyAt(world)), before, "x")
end)

test("the same change can be made time after time", function()
  local world = settledWorld()
  for _ = 1, 6 do
    choose(world, "look", { "sizehuge" })
    world.closePanel()
    world.wait(SAVING)
    eq(world.config.size, "huge")
    world.set({ size = "small" })
    world.wait(1)
  end
  eq(#world.notices, 0, "notices")
end)

test("without python it still answers to both buttons of the mouse", function()
  local world = World.new(table.clone(SETTINGS))
  world.lacksPython = true
  for _, name in { "service", "panel", "widget" } do
    world.start(name)
  end
  settle(world)
  local grip = world.find("grip", "tap")
  assert(grip, "nothing to click")
  world.call("grip", grip.props.onRightClick)
  world.wait(0.1)
  eq(world.isPanelOpen, true, "the panel")
  world.call("grip", grip.props.onClick)
  assert(world.wait(1, function() return world.doing() ~= "stand" end), "a click does nothing")
  eq(world.notices[1], "errors.python")
end)

test("what it cannot do it says once, however often it sleeps or hides, until typing is turned off", function()
  local world = World.new(table.clone(SETTINGS))
  world.lacksPython = true
  for _, name in { "service", "panel", "widget" } do
    world.start(name)
  end
  settle(world)
  for _, wish in { { "quiet", "on" }, { "quiet", "off" }, { "hide" }, { "show" }, { "hide" }, { "show" } } do
    order(world, wish[1], wish[2])
    world.wait(1.5)
  end
  eq(#world.notices, 1, "notices")
  -- Turning it off and on again is asking for another try.
  world.set({ watch_typing = false })
  world.wait(1.5)
  world.set({ watch_typing = true })
  world.wait(1.5)
  eq(#world.notices, 2, "notices after asking again")
end)

test("a coat in a colour of the theme is painted in it", function()
  local world = settledWorld({ coat = "primary" })
  assert(isDrawnIn(world, "#336699"), "not in the colour of the theme")
end)

-- ── Changes of settings, which build it anew ─────────────────────────────────

test("a change of settings finds it where it was, doing what it did", function()
  for _, act in { "coffee", "cook", "stars" } do
    local world = settledWorld()
    order(world, "trick", act)
    waitFor(world, act, 2)
    local span = Brain.find(act).frames / 12
    world.wait(math.min(span / 2, 3))
    local x, y = bodyAt(world)
    world.set({ hat = "crown" })
    world.wait(0.1)
    local newX, newY = bodyAt(world)
    eq(newX, x, act .. ": x")
    eq(newY, y, act .. ": y")
    eq(world.doing(), act)
    if span < 60 then
      -- And it goes on from there: it does not start over.
      assert(world.wait(span - math.min(span / 2, 3) + 0.5, function() return world.doing() == "stand" end), act .. " starts over")
    end
  end
end)

test("left in the air, it stays there through changes, and when Noctalia starts again", function()
  local world = settledWorld({ falls = false })
  carry(world, -300, -500)
  settle(world, 2)
  local x, y = bodyAt(world)
  assert(y < 700, "it is on the floor")
  world.set({ hat = "crown" })
  world.wait(0.5)
  local newX, newY = bodyAt(world)
  eq(newX, x, "x")
  eq(newY, y, "y")
  reboot(world)
  settle(world)
  -- It makes an entrance, which may end somewhere else along the same height.
  newX, newY = bodyAt(world)
  assert(math.abs(newY - y) <= 1, "y after starting again")
end)

test("caught in the air by a change of settings, it comes down from there", function()
  local world = settledWorld()
  order(world, "trick", "balloon")
  waitFor(world, "ballooning", 5)
  world.wait(5)
  local x, y = bodyAt(world)
  world.set({ hat = "crown" })
  world.wait(0.2)
  local newX, newY = bodyAt(world)
  assert(math.abs(newX - x) < 30 and math.abs(newY - y) < 90, `from {x}, {y} to {newX}, {newY}`)
  settle(world, 15)
end)

test("caught in the hand by a change of settings, it flies off the way it was going", function()
  local world = settledWorld()
  swing(world, -1500, -1300)
  local x, y = bodyAt(world)
  world.set({ hat = "crown" })
  world.wait(0.15)
  local newX, newY = bodyAt(world)
  assert(newX < x - 100 and newY < y - 60, `from {x}, {y} to {newX}, {newY}`)
  settle(world, 20)
end)

test("caught in a hand that holds it still, it stays there only if it may be left in the air", function()
  local world = settledWorld({ falls = false })
  for turn, dy in { -500, 200 } do
    hold(world, -100, dy)
    local x, y = bodyAt(world)
    world.set({ hat = if turn == 1 then "crown" else "santa" })
    world.wait(0.5)
    eq(world.doing(), "stand", `turn {turn}`)
    local newX, newY = bodyAt(world)
    assert(math.abs(newX - x) <= 1 and math.abs(newY - y) <= 1, `turn {turn}: from {x}, {y} to {newX}, {newY}`)
  end
  world = settledWorld()
  hold(world, -100, -500)
  local _, y = bodyAt(world)
  world.set({ hat = "crown" })
  world.wait(0.5)
  local _, newY = bodyAt(world)
  assert(newY > y + 40, `it does not fall: from {y} to {newY}`)
  settle(world, 20)
end)

test("spun around until its script starts again, it still lands dizzy", function()
  local world = settledWorld()
  local from = { x = 50, y = 30, t = world.now }
  hand(world, "down")
  for i = 1, 200 do
    local angle = i / 6
    local x, y = 50 + math.cos(angle) * 160 - 160, 30 - 200 + math.sin(angle) * 160
    hand(world, "drag", { x = x, y = y, fromX = from.x, fromY = from.y, fromT = from.t })
  end
  world.wait(0.2)
  world.set({ hat = "crown" })
  waitFor(world, "reel", 10)
end)

test("caught on a walk by a change of settings, it just stops", function()
  local world = settledWorld()
  order(world, "trick", "stroll")
  waitFor(world, "strolling", 2)
  world.wait(1)
  local x, y = bodyAt(world)
  world.set({ hat = "crown" })
  world.wait(0.2)
  eq(world.doing(), "stand")
  local newX, newY = bodyAt(world)
  assert(math.abs(newX - x) < 12, `from {x} to {newX}`)
  eq(newY, y, "y")
end)

test("caught outside of the screen by a change of settings, it still comes back", function()
  for _, trip in { "parachute", "jetpack", "plane" } do
    local world = settledWorld()
    order(world, "trick", trip)
    waitFor(world, "away", 10)
    world.set({ hat = "crown" })
    settle(world)
  end
end)

-- ── What it may notice ───────────────────────────────────────────────────────

local function readsKeys(world)
  return world.companion:find("--typing", 1, true) ~= nil
end

-- Clicks on one of the switches of the panel.
local function flick(world, key)
  if not world.isPanelOpen then
    world.openPanel()
  end
  press(world, world.find("panel", "tabhabits"))
  press(world, world.find("panel", `settings.{key}.label`).children[2])
end

test("told not to watch you type, it stops reading the keyboard while the menu is still open", function()
  local world = settledWorld()
  world.wait(2)
  eq(readsKeys(world), true, "at the start")
  local before = world.entries.service.onLine
  flick(world, "watch_typing")
  world.wait(1.1)
  eq(world.isPanelOpen, true)
  eq(readsKeys(world), false, "switched off")
  -- Whatever the one before had left to say does not count.
  world.state.keys = nil
  before("k 3")
  eq(world.state.keys, nil, "its last words")
  flick(world, "watch_typing")
  world.wait(1.1)
  eq(readsKeys(world), true, "switched on")
end)

test("away or asleep because you said so, it does not read the keyboard", function()
  local world = settledWorld()
  for _, orders in { { { "hide" }, { "show" } }, { { "quiet", "on" }, { "quiet", "off" } } } do
    order(world, orders[1][1], orders[1][2])
    world.wait(1.1)
    eq(readsKeys(world), false, orders[1][1])
    order(world, orders[2][1], orders[2][2])
    world.wait(1.1)
    eq(readsKeys(world), true, orders[2][1])
  end
end)

test("told to follow Claude Code or not, it does as it is told while the menu is open", function()
  local world = settledWorld()
  session(world, 46, "busy")
  world.wait(6)
  eq(world.state.agent.state, "working")
  flick(world, "follow_claude")
  world.wait(0.2)
  eq(world.state.agent.state, "idle", "switched off")
  world.wait(8)
  eq(world.state.agent.state, "idle", "a while later")
  flick(world, "follow_claude")
  world.wait(3)
  eq(world.state.agent.state, "working", "switched on")
  eq(world.isPanelOpen, true)
end)

test("a new time to fall asleep counts at once", function()
  local world = settledWorld()
  eq(world.idleAfter, 300)
  choose(world, "habits", { "sleep_after15" })
  world.wait(0.2)
  eq(world.idleAfter, 900)
end)

test("a title as long as a book is cut short", function()
  local world = settledWorld()
  world.media = { status = "Playing", identity = "Spotify", busName = "org.mpris.MediaPlayer2.spotify", title = string.rep("ñ", 5000), album = "Record", artists = { "Somebody" }, url = "" }
  world.wait(2)
  assert(#world.state.title < 300, `{#world.state.title} bytes`)
  assert(utf8.len(world.state.title), "cut in the middle of a letter")
end)

-- ── Whatever may come ────────────────────────────────────────────────────────

test("an hour of everything at once does not break it", function()
  local seed = math.random(1, 1000000)
  math.randomseed(seed)
  local world = newWorld({ roams = true, pace = "high" })
  local function pick(list)
    return list[math.random(#list)]
  end
  local events = {
    function() throw(world, math.random(-5000, 5000), math.random(-5000, 5000)) end,
    function() hand(world, "down"); hand(world, "tap") end,
    function() hand(world, "stroke") end,
    function() order(world, "trick", pick(Trips.NAMES)) end,
    function() order(world, "trick", pick({ "cook", "wave", "charge", "dizzy", "levitate" })) end,
    function() order(world, pick({ "show", "hide", "toggle" })) end,
    function() order(world, "quiet", pick({ "on", "off" })) end,
    function() order(world, "agent", pick({ "working", "waiting", "done", "failed", "idle" })) end,
    function() session(world, 50, pick({ "busy", "waiting", "idle", "shell" })) end,
    function() world.set({ size = pick({ "small", "medium", "large", "huge" }) }) end,
    function() world.set({ hat = pick({ "none", "cap", "santa", "sombrero" }) }) end,
    function() world.set({ walls = math.random() < 0.5 }) end,
    function() world.set({ falls = math.random() < 0.7 }) end,
    function() world.set({ roams = math.random() < 0.7 }) end,
    function() world.set({ pace = pick({ "minimal", "low", "medium", "high" }) }) end,
    function() world.setAway(math.random() < 0.3) end,
    function()
      if world.isPanelOpen then
        world.closePanel()
      else
        choose(world, "look", { "size" .. pick({ "small", "medium", "large", "huge" }) })
      end
    end,
    function() world.cpu = math.random(100) end,
    function()
      world.outputs = { { name = "A", width = pick({ 1366, 1920, 2560 }), height = pick({ 768, 1080, 1440 }), scale = 1, scaleFactor = 1 } }
      world.call("service", "onOutputsChanged")
    end,
  }
  local ok, err = pcall(function()
    for _ = 1, 700 do
      pick(events)()
      world.wait(math.random() * 10)
    end
    -- And then peace.
    order(world, "agent", "idle")
    session(world, 50, "idle")
    world.setAway(false)
    world.cpu = 5
    world.set({ falls = true })
    world.set({ roams = false })
    order(world, "quiet", "off")
    order(world, "show")
    world.wait(1)
    settle(world, 90)
  end)
  if not ok then
    error(`seed {seed}: {err}`)
  end
end)

print(`{passed} passed, {failed} failed`)
if failed > 0 then
  error("tests failed")
end
