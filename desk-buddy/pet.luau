--!nonstrict
-- The pet itself: a small click-through layer that moves around the screen with it.
--
-- lib/brain.luau decides what it does, lib/ways.luau how it travels, and this file puts it on
-- screen. Resting, it redraws twelve times a second at most; only on the move does it follow the
-- frames of the display. The pointer is handled by grip.luau, a second layer right over its body.

local Acts = require("./lib/acts.luau")
local Art = require("./lib/art.luau")
local Boxes = require("./lib/boxes.luau")
local Brain = require("./lib/brain.luau")
local Floor = require("./lib/floor.luau")
local Hand = require("./lib/hand.luau")
local Jobs = require("./lib/jobs.luau")
local Pen = require("./lib/pen.luau")
local Senses = require("./lib/senses.luau")
local Settings = require("./lib/settings.luau")
local Tag = require("./lib/tag.luau")
local Trips = require("./lib/trips.luau")
local Ways = require("./lib/ways.luau")

-- `ui.*` sizes are multiplied by this; surface sizes and margins are not.
local UI_SCALE = tonumber(noctalia.getSetting("accessibility.ui_scale")) or 1

local FRAME_MS = 1000 / Acts.FPS
-- While moving, a timer backs up the display frames: some compositors send none to a surface that
-- is outside the screen, and it has to find its way back.
local BACKUP_MS = 33
-- Longest step the physics takes, and the longest pause its own clock follows, in seconds.
local MAX_STEP, MAX_PAUSE = 0.05, 0.5
-- Half of what the panel covers in the middle of the screen, shadow and all. That is where it opens
-- unless it is called from the bar.
local PANEL_REACH = 200
-- Its script starts again whenever a setting changes. Within this time it carries on where it was;
-- any later, it makes an entrance.
local BLINK_MS = 6000

local SHEET, BODY = Pen.SHEET, Pen.BODY
-- It turns in steps of this many degrees, about one pixel of the drawing at its outer edge, and
-- not on every frame of the display: redrawing it is most of the work.
local TURN_STEP, TURN_MS = 3, 30
-- The tag over its head: how long each word stays, how long the closing one does, in frames, and
-- how high that one hangs, in units.
local VERB_FRAMES, NOTICE_FRAMES, NOTICE_TOP = Acts.FPS * 7, Acts.FPS * 7, -20

-- ── Settings ─────────────────────────────────────────────────────────────────

local settings, pen, UNIT

local function readSettings()
  settings = {
    roams = Settings.get("roams") ~= false,
    falls = Settings.get("falls") ~= false,
    hasWalls = Settings.get("walls") == true,
    hasTags = Settings.get("captions") ~= false,
    pace = Settings.get("pace"),
    wears = { hat = Settings.get("hat"), glasses = Settings.get("glasses") },
    floorOffset = tonumber(Settings.get("floor_offset")) or 0,
  }
  UNIT = Pen.unitFor(Settings.get("size"))
  pen = Pen.new(UNIT, Art.inksFor(Settings.get("coat"), noctalia.getColor))
end

readSettings()

-- ── Where it is ──────────────────────────────────────────────────────────────

local brain, keys, beat, shift = Brain.new(), Senses.newKeys(), Senses.newBeat(), Jobs.newShift()

local world = { w = 1920, h = 1080, unit = UNIT, floor = 1000, ground = 1000 }
-- Turns what the pen painted into controls, for the scale of this screen.
local toBoxes = Boxes.maker({ ratio = 1 / UI_SCALE })
local x, y, turn = 0, 0, 0
local way, hand, isPressed = nil, nil, false
local clock, last = 0, noctalia.nowMs()
-- `isDizzy` and `pending`, an act or a trip, wait for it to be back on its feet.
local isLeaving, isDizzy, pending = false, false, nil
local glance = { x = 0, y = 0, untilFrame = 0 }
-- The last job it did, and how long the work took, to say so when it is over: { text, since }.
local lastJob, notice = nil, nil

-- ── What it knows ────────────────────────────────────────────────────────────

local feeling = {
  agent = nil, media = nil, isAway = false, isHot = false, isWeak = false, isQuiet = false,
  -- The panel is open: you are looking at it.
  isWatched = false,
  -- What there is to know of a new version of itself: { state, tag, progress, at }. The state is "offer",
  -- "updating", "updated" or "failed", and `tag` what the sign over its head says, in capital letters.
  update = nil,
}

local function floorOf(output)
  local bars = {}
  for _, name in noctalia.getSetting("bar.order") or {} do
    local bar = noctalia.getSetting("bar." .. name)
    if type(bar) == "table" then
      table.insert(bars, bar)
    end
  end
  return output.height - Floor.barHeight(bars, output) - settings.floorOffset - BODY.h * UNIT
end

-- Takes in the screen it is on. Says whether it is any different from the last time.
local function lookAround()
  local name = layer.outputName()
  for _, output in noctalia.outputs() do
    if output.name == name then
      local floor = floorOf(output)
      local isSame = world.w == output.width and world.h == output.height and world.floor == floor
      world = {
        w = output.width,
        h = output.height,
        unit = UNIT,
        floor = floor,
        -- Where it stands. Not the floor when it has been told to stay where it is left.
        ground = if isSame then world.ground else floor,
        hasWalls = settings.hasWalls,
        -- Pixels of the display per pixel of the drawing. Older versions of Noctalia only know the
        -- next whole number, which says that there is a scale but not which.
        scale = output.scaleFactor or if (output.scale or 1) > 1 then nil else 1,
      }
      -- Not knowing the scale, neighbours could let a hairline of background through: every box
      -- reaches a little under the next one.
      toBoxes = Boxes.maker({ ratio = 1 / UI_SCALE, scale = world.scale, bleed = if world.scale then 0 else 0.5 })
      return not isSame
    end
  end
  return false
end

local function hourNow()
  local hour = tonumber(os.date("%H")) or 12
  return if hour >= 7 and hour < 19 then "day" else "night", hour < 6
end

-- What it is busy with while your agent works, if it is not on a break.
local function jobAt(now)
  if feeling.agent ~= "working" then
    return nil
  end
  local job = shift.at(now)
  lastJob = job or lastJob
  return job
end

local function context(now)
  local hour, isLate = hourNow()
  feeling.isTyping = keys.isTyping(now)
  feeling.isUpdating = feeling.update ~= nil and feeling.update.state == "updating"
  feeling.job = jobAt(now)
  return {
    hour = hour,
    isLate = isLate,
    right = (world.w - x) / UNIT - BODY.w,
    left = x / UNIT,
    mood = Senses.moodFor(feeling),
    isWeak = feeling.isWeak,
    -- Nobody sleeps while it puts on a new version: you have just asked for it.
    isQuiet = feeling.isQuiet and not feeling.isUpdating,
    pace = settings.pace,
  }
end

-- Its eyes wander when nothing is going on, and follow what you are choosing for it.
local function lookAt(f)
  if feeling.isWatched then
    return { if x + BODY.w * UNIT / 2 < world.w / 2 then 1 else -1, -1 }
  end
  if f >= glance.untilFrame then
    glance = { x = math.random(-1, 1), y = math.random(-1, 0), untilFrame = f + math.random(14, 60) }
  end
  return { glance.x, glance.y }
end

local function surroundings(f, now)
  local around = keys.look(now, FRAME_MS)
  local _, isLate = hourNow()
  around.look = lookAt(f)
  around.isLate = isLate
  around.wears = settings.wears
  around.progress = if feeling.update then tonumber(feeling.update.progress) else nil
  if feeling.media == "music" and not feeling.isQuiet then
    around.beat = beat.at(now)
  end
  return around
end

-- ── On screen ────────────────────────────────────────────────────────────────

local drawnFrame, drawnTurn, drawnAt, drawnRects = -1, 0, 0, {}
local petAt, gripAt = { x = nil, y = nil }, { x = nil, y = nil }

-- What the tag over its head says, and how high it hangs. Nothing most of the time.
local function tagFor(scene, f)
  if notice then
    notice.since = notice.since or f
    if f - notice.since < NOTICE_FRAMES then
      return notice.text, NOTICE_TOP
    end
    notice = nil
  end
  if not settings.hasTags then
    return nil
  end
  local news = if scene.act.tagFrom and f - scene.since >= scene.act.tagFrom then feeling.update else nil
  if news and news.tag then
    return news.tag, scene.act.top
  end
  local verbs = scene.act.verbs
  if not verbs then
    return nil
  end
  local turn = scene.since + (f - scene.since) // VERB_FRAMES
  return verbs[turn % #verbs + 1], scene.act.top
end

local function paintTag(scene, f)
  local text, top = tagFor(scene, f)
  if text then
    local room = { left = x / UNIT, right = (world.w - x) / UNIT - BODY.w }
    Tag.draw(pen, text, f, Tag.over(scene.act, settings.wears.hat, top), room)
  end
end

-- Draws frame `f`. Says whether it came out any different: most of the time it just stands there.
local function paint(f, now)
  pen.clear()
  local around = surroundings(f, now)
  if hand then
    Ways.drawHeld(pen, f, around, hand.isSick)
  elseif way then
    way.draw(pen, f, around)
  else
    local scene = brain.scene()
    pen.within({ isFlipped = scene.isFlipped }, function()
      scene.act.draw(pen, f - scene.since, around)
    end)
    paintTag(scene, f)
  end
  if Pen.isSame(pen.rects, drawnRects) then
    return false
  end
  drawnRects = pen.rects
  return true
end

local function show(f, now)
  local isNew = f ~= drawnFrame and paint(f, now)
  local tilt = math.round(turn / TURN_STEP) * TURN_STEP
  local isTurned = tilt ~= drawnTurn and (now - drawnAt >= TURN_MS or not (way or hand))
  drawnFrame = f
  if not isNew and not isTurned then
    return
  end
  drawnTurn, drawnAt = tilt, now
  local rects = if tilt % 360 == 0 then pen.rects else Pen.turned(pen.rects, tilt, UNIT)
  layer.render(Boxes.column(SHEET.w * UNIT / UI_SCALE, SHEET.h * UNIT / UI_SCALE, toBoxes(rects)))
end

-- Compositors round both ends of a surface to whole pixels, halves away from zero. One that starts
-- half a pixel before the screen would come out a pixel longer: stretched, with soft edges.
local function offHalves(at)
  local isHalf = at < 0 and math.abs(at * (world.scale or 1) % 1 - 0.5) < 1e-3
  return if isHalf then at + 1 else at
end

local function moveLayer(id, at, left, top)
  left, top = offHalves(math.round(left)), offHalves(math.round(top))
  if at.x == left and at.y == top then
    return
  end
  at.x, at.y = left, top
  noctalia.layer.configure(id, { margins = { left = left, top = top } })
end

local function place()
  -- Strolling, it goes one of its own pixels at a time, which is how it is drawn.
  local left = if way and way.isSlow then x // UNIT * UNIT else x
  moveLayer("pet", petAt, left - SHEET.x * UNIT, y - SHEET.y * UNIT)
  -- The grip holds still while it is pressed: it is what the pointer is measured against.
  if not isPressed then
    moveLayer("grip", gripAt, left, y)
  end
end

-- ── Life ─────────────────────────────────────────────────────────────────────

local needsFrames, interval = nil, nil

-- As often as what it is doing needs, and no more. For a stroll the timer is enough.
local function keepTime()
  local isMoving = way ~= nil or hand ~= nil
  local isFast = isMoving and not (way and way.isSlow)
  if isFast ~= needsFrames then
    needsFrames = isFast
    layer.setNeedsFrameTick(isFast)
  end
  local wanted = if isMoving then BACKUP_MS else math.floor(FRAME_MS * (brain.scene().act.every or 1))
  if wanted ~= interval then
    interval = wanted
    noctalia.setUpdateInterval(wanted)
  end
end

-- Where it stands: on the floor or, if it does not fall, wherever it was left.
local function groundAt(height)
  return if height and not settings.falls then math.clamp(height, 0, world.floor) else world.floor
end

local function heightLeftAt()
  return if world.ground ~= world.floor then math.round(world.ground) else nil
end

local function remember()
  local dir = noctalia.pluginDataDir()
  local text = noctalia.json.encode({ x = math.round(x), y = heightLeftAt() })
  if dir and text then
    noctalia.writeFile(dir .. "/place.json", text)
  end
end

-- Where it was the last time: takes the ground there and returns its x.
local function recall()
  local dir = noctalia.pluginDataDir()
  local text = dir and noctalia.readFile(dir .. "/place.json")
  local saved = text and noctalia.json.decode(text)
  local spot = if type(saved) == "table" then saved else {}
  world.ground = groundAt(tonumber(spot.y))
  return Ways.inside(tonumber(spot.x) or world.w * 0.8, world)
end

local function depart(newWay)
  way = newWay
  drawnFrame = -1
end

local function arrive(f, landing, now)
  local list = {}
  if landing then
    table.insert(list, landing)
  end
  if isDizzy then
    table.insert(list, "reel")
  end
  local trip = nil
  if pending and Brain.find(pending) then
    table.insert(list, pending)
  elseif pending then
    trip = Trips.start(pending, x, world.ground, world)
  end
  way, turn, isDizzy, pending = nil, 0, false, nil
  y = world.ground
  drawnFrame = -1
  brain.arrive(f, list, context(now))
  remember()
  if trip then
    depart(trip)
  end
end

-- Whether it can take up something else right now. If it was only walking, it stops where it is.
local function isFree(f, now)
  if way and way.isCalm and not way.next and not isLeaving then
    arrive(f, nil, now)
  end
  return not way and not hand
end

local function leave()
  noctalia.state.set("last", nil)
  noctalia.state.set("travels", false)
  noctalia.layer.hide("grip")
  noctalia.layer.hide("pet")
end

local function travel(dt, f, now)
  local pose = way.step(dt)
  if pose then
    x, y, turn = pose.x, pose.y, pose.turn
    return
  end
  isDizzy = isDizzy or way.isSick == true
  if way.next then
    depart(way.next)
  elseif isLeaving then
    leave()
  else
    arrive(f, way.land, now)
  end
end

local function live(f, now)
  local ctx = context(now)
  local _, trip = brain.at(f, ctx)
  if trip and settings.roams and not feeling.isWatched then
    depart(Trips.start(trip, x, y, world))
  end
end

local published = {}

local function publish()
  local news = {
    doing = if hand then "held" elseif way then way.name else brain.scene().name,
    travels = way ~= nil or hand ~= nil,
  }
  for key, value in news do
    if published[key] ~= value then
      noctalia.state.set(key, value)
    end
  end
  published = news
end

local function tick()
  local now = noctalia.nowMs()
  local elapsed = math.clamp((now - last) / 1000, 0, MAX_PAUSE)
  local dt = math.min(elapsed, MAX_STEP)
  last = now
  clock += elapsed
  local f = math.floor(clock * Acts.FPS)
  if hand then
    hand.step(dt, now)
    x, y, turn = hand.x, hand.y, hand.swing
  elseif way then
    travel(dt, f, now)
  elseif f ~= drawnFrame then
    live(f, now)
  end
  keepTime()
  place()
  show(f, now)
  publish()
end

function update()
  if needsFrames and noctalia.nowMs() - last < BACKUP_MS then
    return
  end
  tick()
end

function onFrameTick()
  tick()
end

-- ── The hand ─────────────────────────────────────────────────────────────────

-- The edge of the screen the pointer is pushing against. Its positions are relative to the grip.
local function edgeUnder(pointerX, pointerY)
  local px, py = gripAt.x + pointerX, gripAt.y + pointerY
  if py < 2 then
    return "top"
  elseif py > world.h - 3 then
    return "bottom"
  elseif px < 2 then
    return "left"
  elseif px > world.w - 3 then
    return "right"
  end
  return nil
end

-- Loose at `release`, it flies off or falls. Unless it may be left in the air: then that is where it stays.
local function drop(release, now)
  world.ground = world.floor
  local next = Ways.letGo(release, world, not settings.falls)
  if next then
    return depart(next)
  end
  x, y = Ways.inside(x, world), math.clamp(y, 0, world.floor)
  world.ground = y
  arrive(math.floor(clock * Acts.FPS), nil, now)
end

local function letGo(at)
  local vx, vy = hand.speed(at)
  local edge = edgeUnder(hand.pointerX, hand.pointerY)
  isDizzy = hand.isSick
  hand, turn = nil, 0
  drop({ x = x, y = y, vx = vx, vy = vy, edge = edge }, at)
end

local function onHand(event)
  if type(event) ~= "table" or isLeaving then
    return
  end
  local f = math.floor(clock * Acts.FPS)
  if event.phase == "down" then
    isPressed = true
  elseif event.phase == "drag" and isPressed then
    if not hand then
      hand = Hand.new(event.fromX, event.fromY, x, y, event.fromT)
      way, isDizzy, pending, drawnFrame = nil, false, nil, -1
      tick()
    end
    hand.move(event.x, event.y, event.t)
  elseif event.phase == "up" then
    isPressed = false
    if hand then
      letGo(event.t)
      tick()
    end
  elseif event.phase == "tap" then
    isPressed = false
    local now = noctalia.nowMs()
    if isFree(f, now) then
      if brain.scene().name == "gift" then
        -- What is in the present is in the panel.
        noctalia.state.set("wants", { name = "panel", t = now })
      end
      brain.tap(f, context(now))
      tick()
    end
  elseif event.phase == "stroke" and not way and not hand then
    brain.play({ "love" }, f, context(noctalia.nowMs()))
    tick()
  end
end

-- ── What it is told ──────────────────────────────────────────────────────────

-- Plays an act or starts a trip now, or as soon as it lands.
local function perform(name)
  local now = noctalia.nowMs()
  local f = math.floor(clock * Acts.FPS)
  if not isFree(f, now) then
    pending = name
    return
  end
  if Brain.find(name) then
    brain.play({ name }, f, context(now))
  else
    depart(Trips.start(name, x, y, world))
  end
  tick()
end

local function onAsk(ask)
  if type(ask) ~= "table" or hand or isLeaving then
    return
  end
  if Brain.find(ask.name) or table.find(Trips.NAMES, ask.name) then
    perform(ask.name)
  else
    noctalia.log("unknown trick: " .. tostring(ask.name))
  end
end

local function onAgent(agent)
  local state = type(agent) == "table" and agent.state or nil
  feeling.agent = state
  if feeling.isQuiet then
    return
  end
  if state == "done" then
    if settings.hasTags and tonumber(agent.seconds) then
      local job = if lastJob then Brain.find(lastJob) else nil
      notice = { text = `{if job then job.past else "WORKED"} FOR {Tag.elapsed(agent.seconds)}` }
    end
    perform("cheer")
  elseif state == "failed" then
    perform("gloom")
  end
end

-- The news of a new version. Putting it on is a mood: see context().
local ON_UPDATE = { offer = "gift", updated = "reveal", failed = "gloom" }

local function onUpdate(news)
  local before = if feeling.update then feeling.update.state else nil
  feeling.update = if type(news) == "table" then news else nil
  local state = if feeling.update then feeling.update.state else nil
  -- The same thing again is only how far it has got. A present can come back another day.
  if not state or (state == before and state == "updating") then
    return
  end
  if state == "updating" and isFree(math.floor(clock * Acts.FPS), noctalia.nowMs()) then
    tick()
  elseif ON_UPDATE[state] and not feeling.isQuiet and not hand and not isLeaving then
    perform(ON_UPDATE[state])
  end
end

-- If the panel is right over it, it comes out to show how it looks.
local function comeOut()
  if not feeling.isWatched or feeling.isQuiet or not settings.roams then
    return
  end
  local trip = Trips.aside(x, world, PANEL_REACH * UI_SCALE)
  if trip and isFree(math.floor(clock * Acts.FPS), noctalia.nowMs()) then
    depart(trip)
    tick()
  end
end

local function onShown(isShown)
  if isShown == false and not isLeaving then
    isLeaving, hand, isPressed = true, nil, false
    depart(Trips.exit(x, world))
  elseif isShown and isLeaving then
    isLeaving = false
    depart(Ways.peek(if x > world.w / 2 then 1 else -1, world))
  end
end

local function watch(key, fn)
  noctalia.state.watch(key, fn)
end

local function follow(key, field)
  feeling[field] = noctalia.state.get(key)
  watch(key, function(value)
    feeling[field] = value
  end)
end

follow("media", "media")
follow("away", "isAway")
follow("hot", "isHot")
follow("weak", "isWeak")
follow("quiet", "isQuiet")
follow("editing", "isWatched")
watch("editing", comeOut)
feeling.agent = (noctalia.state.get("agent") or {}).state
feeling.update = noctalia.state.get("update")
watch("agent", onAgent)
watch("update", onUpdate)
watch("hand", onHand)
watch("ask", onAsk)
watch("shown", onShown)
watch("keys", function(pressed)
  keys.press(pressed.n, noctalia.nowMs())
end)
watch("beat", function()
  beat.hit(noctalia.nowMs())
end)
watch("outputs", function()
  if not lookAround() then
    return
  end
  if way and not isLeaving then
    -- The trip was planned for another screen: it drops in on this one instead.
    depart(Trips.entrance(Ways.inside(x, world), world))
  elseif not way and not hand then
    x, y = Ways.inside(x, world), world.ground
  end
end)

-- Settings apply on the spot: it does not even stop what it is doing.
local function applySettings()
  local before = UNIT
  readSettings()
  local isStanding = not way and not hand
  local wasOnFloor = world.ground == world.floor
  local isMoved = lookAround()
  if UNIT ~= before and isLeaving then
    -- Nobody will see it go: it is gone.
    way = nil
    return leave()
  elseif UNIT ~= before then
    -- Another size, another drawing: it starts over from the ground, its middle where it was.
    way, hand, isPressed, isDizzy, turn = nil, nil, false, false, 0
    x, y = Ways.inside(x + (before - UNIT) * BODY.w / 2, world), world.ground
  elseif isStanding and isMoved then
    x, y = Ways.inside(x, world), world.ground
  elseif isStanding and settings.falls and not wasOnFloor then
    world.ground = world.floor
    depart(Ways.toss({ x = x, y = y, vx = 0, vy = 0 }, world))
  end
  drawnFrame, drawnRects = -1, {}
  tick()
  comeOut()
end

Settings.watch(applySettings)
-- The theme has another colour for its coat.
watch("coat", applySettings)

function onConfigChanged()
  applySettings()
end

-- ── From one life to the next ────────────────────────────────────────────────

function onExit()
  if isLeaving then
    return
  end
  local f, now = math.floor(clock * Acts.FPS), noctalia.nowMs()
  local vx, vy = 0, 0
  if hand then
    vx, vy = hand.speed(now)
  end
  noctalia.state.set("last", {
    at = now,
    unit = UNIT,
    x = x,
    y = y,
    vx = vx,
    vy = vy,
    turn = turn,
    isDizzy = isDizzy or (hand ~= nil and hand.isSick),
    -- In the hand it has left the place where it was.
    ground = if hand then nil else heightLeftAt(),
    isTravelling = way ~= nil or hand ~= nil,
    isHeld = hand ~= nil,
    brain = brain.memory(f),
    shift = shift.memory(),
    -- When the last news of a new version were told, so as not to act on them twice.
    newsAt = if feeling.update then feeling.update.at else nil,
    notice = if notice then { text = notice.text, age = f - (notice.since or f) } else nil,
  })
end

-- With a new version on, it comes out of the box where it got into the old one.
local function enter()
  x = recall()
  if feeling.update and feeling.update.state == "updated" and not feeling.isQuiet then
    y = world.ground
    return brain.play({ "reveal" }, 0, context(noctalia.nowMs()))
  end
  y = -SHEET.h * UNIT
  depart(Trips.entrance(x, world))
end

-- Carries on from what the one before it left. A trip cannot be resumed: in the air it falls from
-- there, on foot it stops. If you had it in your hand, it is as if you had let go.
local function goOn(before)
  local grown, bw, bh = before.unit - UNIT, BODY.w * UNIT, BODY.h * UNIT
  local wasAt = { x = before.x + grown * BODY.w / 2, y = before.y + grown * BODY.h }
  world.ground = groundAt(before.ground)
  x, y = Ways.inside(wasAt.x, world), world.ground
  shift = Jobs.newShift(before.shift)
  notice = if before.notice then { text = before.notice.text, since = -before.notice.age } else nil
  if not before.isTravelling then
    return brain.resume(before.brain, 0)
  end
  local isAside = wasAt.x < -bw / 2 or wasAt.x > world.w - bw / 2
  if isAside or wasAt.y < -bh / 2 or wasAt.y > y + bh / 2 then
    -- It was out of the screen.
    y = -SHEET.h * UNIT
    depart(Trips.entrance(x, world))
  elseif wasAt.y < y - 1 then
    x, y, isDizzy = wasAt.x, wasAt.y, before.isDizzy == true
    local tilt = (before.turn + 180) % 360 - 180
    -- An older version may have left it without the speed.
    local release = { x = x, y = y, vx = before.vx or 0, vy = before.vy or 0, turn = tilt }
    if before.isHeld then
      drop(release, noctalia.nowMs())
    else
      depart(Ways.toss(release, world))
    end
  end
end

-- The new version takes over from the old one so fast that the pet has not even left the screen.
local function hasJustGrown(before)
  local news = feeling.update
  return news ~= nil and news.state == "updated" and news.at ~= before.newsAt and not feeling.isQuiet
end

lookAround()
local before = noctalia.state.get("last")
if type(before) == "table" and noctalia.nowMs() - before.at < BLINK_MS then
  goOn(before)
  if hasJustGrown(before) then
    perform("reveal")
  end
else
  enter()
end
if noctalia.state.get("shown") == false then
  -- It was on its way out when its script was reloaded.
  leave()
end
tick()
