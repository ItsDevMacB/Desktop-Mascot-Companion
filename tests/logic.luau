--!nonstrict
local Acts = require("./lib/acts")
local Art = require("./lib/art")
local Body = require("./lib/body")
local Brain = require("./lib/brain")
local Floor = require("./lib/floor")
local Gifts = require("./lib/gifts")
local Hand = require("./lib/hand")
local Jobs = require("./lib/jobs")
local Media = require("./lib/media")
local Moods = require("./lib/moods")
local Pen = require("./lib/pen")
local Release = require("./lib/release")
local Senses = require("./lib/senses")
local Sessions = require("./lib/sessions")
local Tag = require("./lib/tag")
local Trips = require("./lib/trips")
local Wardrobe = require("./lib/wardrobe")
local Ways = require("./lib/ways")

local passed, failed = 0, 0
local function test(name, fn)
  local ok, err = pcall(fn)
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

local UNIT = 3
local WORLD = { w = 1920, h = 1080, unit = UNIT, ground = 1080 - Pen.BODY.h * UNIT }
local BW, BH = Pen.BODY.w * UNIT, Pen.BODY.h * UNIT
local AROUND = { look = { 0, 0 } }

-- Runs a way and everything that follows it. Returns the names it went through, where it ended
-- and how long it took, checking on the way that nothing it draws is broken.
local function travel(way, dt)
  dt = dt or 1 / 60
  local names, time, last, turns, high = {}, 0, nil, 0, math.huge
  while way do
    table.insert(names, way.name)
    local pose = way.step(dt)
    while pose do
      last = pose
      turns = math.max(turns, math.abs(pose.turn))
      high = math.min(high, pose.y)
      assert(pose.x == pose.x and pose.y == pose.y and pose.turn == pose.turn, way.name .. ": NaN")
      local pen = Pen.new(UNIT, Art.INKS)
      way.draw(pen, math.floor(time * 12), AROUND)
      for _, r in pen.rects do
        assert(r.fill ~= nil, way.name .. ": unknown ink")
        assert(r.fade == 1, way.name .. ": see-through")
      end
      time += dt
      assert(time < 40, way.name .. ": never ends")
      pose = way.step(dt)
    end
    if not way.next then
      return names, last, time, way, turns, high
    end
    way = way.next
  end
  error("no way to travel")
end

local function has(list, name)
  return table.find(list, name) ~= nil
end

-- ── Coat ─────────────────────────────────────────────────────────────────────

test("the coat takes a hex color, a color of the theme, or falls back to its own", function()
  local function colorOf(role) return if role == "primary" then "#4488cc" else nil end
  eq(Art.inksFor("#112233", colorOf).o, "#112233")
  eq(Art.inksFor("#112233ff", colorOf).o, "#112233")
  eq(Art.inksFor("primary", colorOf).o, "#4488cc")
  for _, odd in { "", "nonsense", "#12", false } do
    eq(Art.inksFor(odd, colorOf).o, "#d97757", "odd one")
  end
  eq(Art.inksFor("primary").o, "#d97757")
end)

-- ── Pen ──────────────────────────────────────────────────────────────────────

-- A half-covered pixel lets a compositor that blurs behind layers show its blurred wallpaper
-- there, which looks like a pale outline. So every edge falls on a whole pixel, tilted or not.
test("tilted, it is still made of whole cells", function()
  for _, unit in { 1.5, 2, 3, 4, 6 } do
    local pen = Pen.new(unit, Art.INKS)
    Acts.stand.draw(pen, 0, AROUND)
    for degrees = -180, 180, 3 do
      local rects = Pen.turned(pen.rects, degrees, unit)
      assert(#rects > 0 and #rects < 260, #rects .. " boxes at " .. degrees)
      for _, r in rects do
        for _, edge in { r.x, r.y, r.x + r.w, r.y + r.h } do
          assert(math.abs(edge / unit - math.round(edge / unit)) < 1e-6, `edge at {edge} for unit {unit}`)
        end
      end
    end
  end
end)

local function areaOf(rects, unit)
  local cells = {}
  for _, r in rects do
    for cx = math.round(r.x / unit), math.round((r.x + r.w) / unit) - 1 do
      for cy = math.round(r.y / unit), math.round((r.y + r.h) / unit) - 1 do
        cells[cx * 1000 + cy] = r.fill
      end
    end
  end
  local count = 0
  for _ in cells do count += 1 end
  return count, cells
end

test("a white sprite that floats has a dark edge on every side", function()
  for size, rows in { Art.ZED, Art.NOTES[1], Art.NOTES[2] } do
    local pen = Pen.new(UNIT, Art.INKS)
    pen.float(rows, 0, 0, 1 + size / 2)
    local paint = {}
    for _, r in pen.rects do
      for x = r.x, r.x + r.w - 1 do
        for y = r.y, r.y + r.h - 1 do
          paint[x * 1000 + y] = r.fill
        end
      end
    end
    local whites = 0
    for at, fill in paint do
      if fill == Art.INKS.w then
        whites += 1
        for _, beside in { at - 1000, at + 1000, at - 1, at + 1 } do
          assert(paint[beside], "a white side with nothing beside it")
        end
      end
    end
    assert(whites > 0, "there is something white")
  end
end)

test("turning keeps its shape, and quarter turns are exact", function()
  local pen = Pen.new(2, Art.INKS)
  Acts.stand.draw(pen, 0, AROUND)
  local whole = areaOf(pen.rects, 2)
  for degrees = -180, 180, 9 do
    local turned = areaOf(Pen.turned(pen.rects, degrees, 2), 2)
    assert(math.abs(turned - whole) < whole * 0.06, `{turned} cells of {whole} at {degrees}`)
  end
  eq((areaOf(Pen.turned(pen.rects, 90, 2), 2)), whole)
  eq((areaOf(Pen.turned(pen.rects, -180, 2), 2)), whole)
end)

test("things vanish by losing pixels, not by turning see-through", function()
  local pen = Pen.new(3, Art.INKS)
  local counts = {}
  for _, fade in { 1, 0.7, 0.4, 0.1 } do
    pen.clear()
    pen.within({ fade = fade }, function() pen.art(Art.HEART, 0, 0, 2) end)
    for _, r in pen.rects do eq(r.fade, 1) end
    table.insert(counts, (areaOf(pen.rects, 3)))
  end
  assert(counts[1] > counts[2] and counts[2] > counts[3] and counts[3] > counts[4], table.concat(counts, " "))
end)

-- Every see-through box has to lie on solid ones painted before it, all of it.
local function assertGlazed(rects, unit, what)
  local solid = {}
  for _, r in rects do
    for cx = r.x // unit, (r.x + r.w) // unit - 1 do
      for cy = r.y // unit, (r.y + r.h) // unit - 1 do
        local cell = cx * 1000 + cy
        if r.fade == 1 then
          solid[cell] = true
        else
          assert(solid[cell], `{what}: see-through over nothing at {cx},{cy}`)
        end
      end
    end
  end
end

-- ── Drawing ──────────────────────────────────────────────────────────────────

for _, group in { Acts, Moods, Jobs, Gifts } do
  for name, act in group do
    if type(act) == "table" and act.draw then
      test("draws every frame of " .. name, function()
        for f = 0, if act.frames == math.huge then 420 else act.frames - 1 do
          local pen = Pen.new(UNIT, Art.INKS)
          act.draw(pen, f, {
            look = { 0, 0 }, beat = if name == "dance" then f / 6 else nil,
            taps = f, tapAge = f % 20, heat = (f % 100) / 100, sparks = { { n = f, age = f % 30 } }, isLate = f % 2 == 0,
          })
          assert(#pen.rects > 0, "nothing drawn at frame " .. f)
          assert(#pen.rects < 160, #pen.rects .. " boxes at frame " .. f)
          for _, r in pen.rects do
            assert(r.fill ~= nil, "unknown ink at frame " .. f)
            assert(r.fade > 0 and r.fade <= 1, "fade " .. r.fade .. " at frame " .. f)
            assert(r.w > 0 and r.h > 0, "empty box at frame " .. f)
          end
          assertGlazed(pen.rects, UNIT, "frame " .. f)
        end
      end)
    end
  end
end

-- ── Wardrobe ─────────────────────────────────────────────────────────────────

local function cellsOf(act, f, wears)
  local pen = Pen.new(2, Art.INKS)
  act.draw(pen, f, { look = { 0, 0 }, wears = wears })
  return select(2, areaOf(pen.rects, 2))
end

test("it has no mouth, nor anything that passes for one", function()
  -- Between its eyes, in units from its left side.
  for _, view in { { from = 13, to = 23 }, { isTurned = true, from = 19, to = 26 } } do
    for _, eyes in { "open", "shut", "wide", "happy", "dizzy", "fierce" } do
      local pen = Pen.new(1, Art.INKS)
      Body.draw(pen, { isTurned = view.isTurned, eyes = eyes, isBlushing = true })
      for _, r in pen.rects do
        local left, right = r.x - Pen.SHEET.x, r.x - Pen.SHEET.x + r.w
        local isBetween = right > view.from and left < view.to
        assert(not isBetween or r.fill == Art.INKS.o or r.fill == Art.INKS.a, `{eyes}: {r.fill} at {left}`)
      end
    end
  end
end)

test("everything in the wardrobe shows, from the front and turned", function()
  for _, act in { Acts.stand, Jobs.brew } do
    local bare = cellsOf(act, 20, nil)
    for kind, names in { hat = Wardrobe.HATS, glasses = Wardrobe.GLASSES } do
      for _, name in names do
        local changed = 0
        for cell, fill in cellsOf(act, 20, { [kind] = name }) do
          if bare[cell] ~= fill then changed += 1 end
        end
        assert(changed > 15, `{name} hardly shows: {changed}`)
      end
    end
  end
end)

test("its portrait with each thing on fits in the frame", function()
  for kind, names in { hat = Wardrobe.HATS, glasses = Wardrobe.GLASSES } do
    local bare = Wardrobe.portrait(kind, "none", Art.INKS, 2)
    for _, name in names do
      local rects, width, height = Wardrobe.portrait(kind, name, Art.INKS, 2)
      assert(#rects > #bare, name .. " does not show")
      for _, r in rects do
        assert(r.x >= 0 and r.y >= 0 and r.x + r.w <= width and r.y + r.h <= height, name .. " sticks out")
      end
    end
  end
end)

test("nothing on, or something nobody has heard of, changes nothing", function()
  local bare = cellsOf(Acts.stand, 20, nil)
  for _, wears in { {}, { hat = "none", glasses = "none" }, { hat = "bathtub", glasses = "windscreen" } } do
    local count = 0
    for cell, fill in cellsOf(Acts.stand, 20, wears) do
      eq(bare[cell], fill)
      count += 1
    end
    assert(count > 0)
  end
end)

test("it takes its own hat off for a job that comes with one", function()
  for _, name in { "cook", "conjure" } do
    local bare, dressed = cellsOf(Jobs[name], 20, nil), cellsOf(Jobs[name], 20, { hat = "tophat" })
    for cell, fill in dressed do
      eq(bare[cell], fill, name)
    end
  end
  local bare, dressed = cellsOf(Acts.sun, 30, nil), cellsOf(Acts.sun, 30, { glasses = "hearts" })
  for cell, fill in dressed do
    eq(bare[cell], fill, "sun")
  end
end)

-- ── Leaving the screen ───────────────────────────────────────────────────────

for _, rate in { 1 / 30, 1 / 60, 1 / 144 } do
  local at = ` at {math.round(1 / rate)} Hz`
  test("pushed out through the top, it parachutes back" .. at, function()
    local names, last = travel(Ways.letGo({ x = 700, y = -60, vx = 0, vy = -200 }, WORLD), rate)
    assert(has(names, "parachuting") or has(names, "umbrella"), table.concat(names, " > "))
    assert(last.y <= WORLD.ground, "landed below the ground")
  end)
  test("hurled out through the top, it comes back in style" .. at, function()
    local names = travel(Ways.letGo({ x = 700, y = 500, vx = 0, vy = -4200 }, WORLD), rate)
    assert(has(names, "abducted") or has(names, "meteor"), table.concat(names, " > "))
  end)
  test("dropped out through the bottom, it resurfaces with a jetpack" .. at, function()
    local names, last = travel(Ways.letGo({ x = 700, y = 1060, vx = 0, vy = 0 }, WORLD), rate)
    assert(has(names, "falling_out") and has(names, "resurfacing"), table.concat(names, " > "))
    assert(math.abs(last.x - 700) < 20, "came back somewhere else: " .. last.x)
  end)
  test("smashed against the floor, it goes through it" .. at, function()
    local names = travel(Ways.letGo({ x = 700, y = 500, vx = 0, vy = 3000 }, WORLD), rate)
    assert(has(names, "resurfacing"), table.concat(names, " > "))
  end)
  test("hurled out through a side, it glides back in from the other one" .. at, function()
    for side = -1, 1, 2 do
      local names, last = travel(Ways.letGo({ x = 900, y = 500, vx = side * 3200, vy = -300 }, WORLD), rate)
      assert(has(names, "gliding"), table.concat(names, " > "))
      assert(last.x > 0 and last.x < WORLD.w - BW, "landed outside at " .. last.x)
    end
  end)
  test("left past a side, it peeks and comes back" .. at, function()
    for _, x in { -80, 1900 } do
      local names, last = travel(Ways.letGo({ x = x, y = 900, vx = 0, vy = 0 }, WORLD), rate)
      eq(names[1], "peeking")
      assert(last.x > 0 and last.x < WORLD.w - BW, "stayed outside at " .. last.x)
    end
  end)
end

test("pushing against an edge is enough to leave, wherever it was grabbed", function()
  local function leaving(edge, x, y)
    return travel(Ways.letGo({ x = x, y = y, vx = 0, vy = 0, edge = edge }, WORLD))
  end
  local top = leaving("top", 700, -5)
  assert(has(top, "parachuting") or has(top, "umbrella"))
  assert(has(leaving("bottom", 700, 1000), "resurfacing"))
  eq(leaving("left", -20, 500)[1], "peeking")
  eq(leaving("right", 1830, 500)[1], "peeking")
end)

test("the top and the bottom are different trips", function()
  local top = travel(Ways.letGo({ x = 700, y = -60, vx = 0, vy = 0 }, WORLD))
  local bottom = travel(Ways.letGo({ x = 700, y = 1060, vx = 0, vy = 0 }, WORLD))
  assert(table.concat(top) ~= table.concat(bottom))
end)

test("any throw ends on the ground, inside the screen", function()
  math.randomseed(7)
  for _ = 1, 400 do
    local release = {
      x = math.random(-90, 1900), y = math.random(-60, 1070),
      vx = math.random(-5000, 5000), vy = math.random(-5000, 5000),
    }
    local _, last, _, way = travel(Ways.letGo(release, WORLD))
    assert(last.x >= -1 and last.x <= WORLD.w - BW + 1, `x {last.x} after {release.x},{release.y},{release.vx},{release.vy}`)
    assert(way.land ~= nil or way.name == "peeking", way.name .. " has no landing")
  end
end)

test("a long gentle drop opens the parachute, a short one does not", function()
  assert(has(travel(Ways.letGo({ x = 700, y = 200, vx = 0, vy = 0 }, WORLD)), "parachuting"))
  assert(not has(travel(Ways.letGo({ x = 700, y = 900, vx = 0, vy = 0 }, WORLD)), "parachuting"))
end)

test("a gentle release stays put when it is told to", function()
  eq(Ways.letGo({ x = 700, y = 300, vx = 30, vy = 0 }, WORLD, true), nil)
  assert(Ways.letGo({ x = 700, y = 300, vx = 1200, vy = 0 }, WORLD, true) ~= nil)
end)

-- ── Walls ────────────────────────────────────────────────────────────────────

local WALLED = table.clone(WORLD)
WALLED.hasWalls = true

test("with walls nothing gets it out of the screen", function()
  math.randomseed(11)
  for _ = 1, 300 do
    local way = Ways.letGo({
      x = math.random(0, WORLD.w - BW), y = math.random(0, 900),
      vx = math.random(-6000, 6000), vy = math.random(-6000, 6000),
    }, WALLED)
    while way do
      local pose = way.step(1 / 60)
      while pose do
        assert(pose.x > -1 and pose.x < WORLD.w - BW + 1, `{way.name}: x {pose.x}`)
        -- At the ceiling it may poke out for the one frame it takes to turn around.
        assert(pose.y > -110 and pose.y <= WORLD.ground, `{way.name}: y {pose.y}`)
        pose = way.step(1 / 60)
      end
      assert(way.name == "flying" or way.name == "parachuting", way.name)
      way = way.next
    end
  end
end)

test("with walls it hits all four of them, and comes down on its feet", function()
  local way = Ways.letGo({ x = 900, y = 500, vx = 5000, vy = -3500 }, WALLED)
  local last, left, right, top = nil, false, false, false
  for _ = 1, 3000 do
    local pose = way.step(1 / 60)
    if not pose then break end
    last = pose
    assert(pose.x >= -1 and pose.x <= WORLD.w - BW + 1 and pose.y >= 0, `out at {pose.x}, {pose.y}`)
    left, right, top = left or pose.x <= 0, right or pose.x >= WORLD.w - BW, top or pose.y == 0
  end
  assert(left and right and top, "missed a wall")
  eq(last.turn, 0)
  eq(last.y, WORLD.ground)
  assert(way.isSick, "all that and it is fine?")
end)

test("with walls, dropped past an edge it comes back in", function()
  for _, release in { { -90, 500 }, { 1900, 500 }, { 700, -70 }, { 700, 1070 } } do
    local names, last = travel(Ways.letGo({ x = release[1], y = release[2], vx = 0, vy = 0, edge = "left" }, WALLED))
    assert(last.x > -1 and last.x < WORLD.w - BW + 1 and last.y <= WORLD.ground, table.concat(names, " > "))
    assert(not has(names, "resurfacing") and not has(names, "peeking"), table.concat(names, " > "))
  end
end)

test("told to leave, it leaves, walls or not", function()
  assert(has(travel(Trips.start("saucer", 900, WORLD.ground, WALLED)), "abducted"))
  assert(has(travel(Trips.start("parachute", 900, WORLD.ground, WALLED)), "parachuting"))
end)

test("the trips it takes on its own never leave a walled screen", function()
  math.randomseed(5)
  for _, name in Brain.TRIPS do
    for _, x in { 8, 900, 1800 } do
      local names, last, _, _, _, high = travel(Trips.start(name, x, WORLD.ground, WALLED))
      assert(high > -60, `{name} went up to {high}`)
      assert(last.x >= -1 and last.x <= WORLD.w - BW + 1, name .. " ends at " .. last.x)
      assert(not has(names, "away"), name .. " left")
    end
  end
end)

test("climbing, it sticks to the wall and to the ceiling", function()
  for _, x in { 200, 1600 } do
    local way = Trips.start("climb", x, WORLD.ground, WORLD)
    local isOnWall, isOnCeiling = false, false
    local pose = way.step(1 / 60)
    while pose do
      isOnWall = isOnWall or math.abs(pose.turn) == 90
      if math.abs(pose.turn) == 180 then
        isOnCeiling = true
        eq(pose.y, 0)
      end
      pose = way.step(1 / 60)
    end
    assert(isOnWall and isOnCeiling)
    eq(way.next.name, "flying")
  end
end)

test("works on small, tall and short screens", function()
  for _, size in { { 800, 600 }, { 1080, 1920 }, { 3440, 1440 }, { 1366, 300 } } do
    local world = { w = size[1], h = size[2], unit = 2, ground = size[2] - 48 }
    for _, vy in { -4000, -100, 3000 } do
      local _, last = travel(Ways.letGo({ x = 200, y = 100, vx = 900, vy = vy }, world))
      assert(last.x >= -1 and last.x <= world.w - 71, "outside on " .. size[1])
    end
    travel(Ways.balloon(100, 500, world, false))
    travel(Ways.saucer(100, world))
    travel(Ways.jetpack(100, world))
    for _, name in Trips.NAMES do
      local _, last = travel(Trips.start(name, 200, world.ground, world))
      assert(last.x >= -1 and last.x <= world.w - 71, `{name} outside on {size[1]}`)
      assert(last.y <= world.ground, `{name} under the floor on {size[1]}`)
    end
  end
end)

test("strolls and balloon trips arrive", function()
  local _, last = travel(Ways.walk(300, 900, WORLD, 26))
  assert(math.abs(last.x - 900) < 12)
  _, last = travel(Ways.walk(900, 300, WORLD, 70))
  assert(math.abs(last.x - 300) < 12)
  local names, _, _, _ = travel(Ways.balloon(200, 1200, WORLD, true))
  eq(names[1], "ballooning")
end)

test("every trip on request ends on the ground", function()
  for _, name in Trips.NAMES do
    for _, x in { 10, 900, 1800 } do
      local names, last = travel(Trips.start(name, x, WORLD.ground, WORLD))
      assert(last.x >= -1 and last.x <= WORLD.w - BW + 1, name .. " ends at " .. last.x)
      if name == "parachute" then
        assert(has(names, "parachuting"), table.concat(names, " > "))
      elseif name == "saucer" then
        assert(has(names, "abducted"), table.concat(names, " > "))
      elseif name == "meteor" then
        assert(has(names, "meteor"), table.concat(names, " > "))
      end
    end
  end
  eq(Trips.start("nowhere", 0, 0, WORLD), nil)
end)

test("shows up inside and runs off outside", function()
  for _ = 1, 20 do
    local _, last = travel(Trips.entrance(600, WORLD))
    assert(last.x >= 0 and last.x <= WORLD.w - BW)
  end
  local _, last = travel(Trips.exit(200, WORLD))
  assert(last.x < -BW * 1.4)
  _, last = travel(Trips.exit(1700, WORLD))
  assert(last.x > WORLD.w)
end)

-- ── Hand ─────────────────────────────────────────────────────────────────────

local function spin(turns, seconds, hz)
  local hand = Hand.new(500, 500, 450, 480, 0)
  local steps = math.floor(seconds * hz)
  for i = 1, steps do
    local angle = turns * 2 * math.pi * i / steps
    local t = seconds * 1000 * i / steps
    hand.move(500 + 90 * math.sin(angle), 500 - 90 * (1 - math.cos(angle)), t)
    hand.step(1 / hz, t)
  end
  return hand
end

test("spinning it makes it dizzy, either way round", function()
  assert(spin(4, 2, 60).isSick)
  assert(spin(-4, 2, 60).isSick)
  assert(spin(4, 2, 25).isSick)
end)
test("one turn, a slow turn or shaking do not", function()
  assert(not spin(1, 0.6, 60).isSick)
  assert(not spin(4, 30, 60).isSick)
  local hand = Hand.new(500, 500, 450, 480, 0)
  for i = 1, 200 do
    hand.move(500 + 60 * math.sin(i * 0.8), 500, i * 16)
    hand.step(0.016, i * 16)
  end
  assert(not hand.isSick)
end)
test("measures the throw, and forgets it when the hand stops", function()
  local hand = Hand.new(100, 100, 60, 70, 0)
  for i = 1, 10 do
    hand.move(100 + i * 16, 100 - i * 8, i * 16)
  end
  local vx, vy = hand.speed(165)
  assert(math.abs(vx - 1000) < 5 and math.abs(vy + 500) < 5, `{vx},{vy}`)
  eq(hand.x, 220)
  eq((hand.speed(400)), 0)
end)

-- ── Brain ────────────────────────────────────────────────────────────────────

local function context(more)
  local ctx = { hour = "day", isLate = false, right = 200, left = 200 }
  for k, v in more or {} do
    ctx[k] = v
  end
  return ctx
end

test("left alone it does many different things", function()
  math.randomseed(3)
  local brain, seen, trips, kinds = Brain.new(), {}, {}, 0
  for f = 0, 12 * 60 * 15 do
    local scene, trip = brain.at(f, context())
    if not seen[scene.name] then
      seen[scene.name] = true
      kinds += 1
    end
    if trip then
      trips[trip] = true
      brain.arrive(f, {}, context())
    end
  end
  assert(kinds >= 9, "only " .. kinds)
  for _, name in Brain.TRIPS do
    assert(trips[name], "misses " .. name)
  end
end)

test("each pace does more on its own than the one before", function()
  local function count(pace)
    math.randomseed(9)
    local brain, scenes, last = Brain.new(), 0, nil
    for f = 0, 12 * 60 * 10 do
      local scene, trip = brain.at(f, context({ pace = pace }))
      if trip then
        brain.arrive(f, {}, context({ pace = pace }))
      end
      if scene.name ~= "stand" and scene.name ~= last then
        scenes += 1
      end
      last = scene.name
    end
    return scenes
  end
  local minimal, low, medium, high = count("minimal"), count("low"), count("medium"), count("high")
  local all = `{minimal} {low} {medium} {high}`
  assert(minimal >= 4, "at the lowest pace it does nothing: " .. all)
  assert(low > minimal * 1.5 and medium > low * 1.5 and high > medium * 1.2, all)
end)

test("a new pace counts right away, even in the middle of a long rest", function()
  local brain = Brain.new()
  for f = 0, 12 * 20 do
    eq(brain.at(f, context({ pace = "minimal" })).name, "stand")
  end
  local _, trip = brain.at(12 * 20 + 1, context({ pace = "high" }))
  assert(trip or brain.scene().name ~= "stand", "still resting")
end)

test("goes from one job to the next, and takes a break", function()
  local brain, seen = Brain.new(), {}
  for f = 0, 40 do brain.at(f, context({ mood = "cook" })) end
  eq(brain.scene().name, "cook")
  for f = 41, 80 do brain.at(f, context({ mood = "forge" })) end
  eq(brain.scene().name, "forge")
  for f = 81, 90 do brain.at(f, context()) end
  eq(brain.scene().name, "stand")
  math.randomseed(2)
  local shift, breaks = Jobs.newShift(), 0
  for t = 0, 60 * 12 do
    local name = shift.at(t * 1000)
    if name then
      seen[name] = true
      assert(Jobs[name] or Moods[name], name)
    else
      breaks += 1
    end
  end
  for _, name in Jobs.NAMES do
    assert(seen[name], "never does " .. name)
  end
  assert(breaks > 30 and breaks < 260, breaks .. " seconds of break")
end)

test("a mood starts, lasts, and closes with its outro", function()
  local brain = Brain.new()
  for f = 0, 100 do brain.at(f, context()) end
  for f = 101, 160 do brain.at(f, context({ mood = "typing" })) end
  eq(brain.scene().name, "typing")
  for f = 161, 170 do brain.at(f, context()) end
  eq(brain.scene().name, "submit")
  for f = 171, 200 do brain.at(f, context()) end
  eq(brain.scene().name, "stand")
end)

test("a mood that flickers does not start", function()
  local brain = Brain.new()
  for f = 0, 40 do
    brain.at(f, context({ mood = if f % 3 == 0 then "dance" else nil }))
    assert(brain.scene().name ~= "dance")
  end
end)

test("wakes up with a start", function()
  local brain = Brain.new()
  for f = 0, 60 do brain.at(f, context({ mood = "sleep" })) end
  eq(brain.scene().name, "sleep")
  for f = 61, 70 do brain.at(f, context()) end
  eq(brain.scene().name, "startle")
end)

test("do not disturb keeps it asleep whatever happens", function()
  local brain = Brain.new()
  for f = 0, 60 do brain.at(f, context({ mood = "dance", isQuiet = true })) end
  eq(brain.scene().name, "sleep")
end)

test("five quick taps make it dizzy, slow ones do not", function()
  local brain = Brain.new()
  brain.at(0, context())
  for i = 1, 5 do brain.tap(i * 6, context()) end
  eq(brain.scene().name, "dizzy")
  brain = Brain.new()
  for i = 1, 8 do
    brain.tap(i * 40, context())
    assert(brain.scene().name ~= "dizzy")
  end
end)

test("a tap in the middle of a mood does its trick and goes back", function()
  local brain = Brain.new()
  for f = 0, 40 do brain.at(f, context({ mood = "dance" })) end
  brain.tap(41, context())
  assert(brain.scene().name ~= "dance")
  for f = 42, 200 do brain.at(f, context({ mood = "dance" })) end
  eq(brain.scene().name, "dance")
end)

test("what it is asked to do outlasts the mood it is in", function()
  local dancing = context({ mood = "dance" })
  local brain = Brain.new()
  for f = 0, 40 do brain.at(f, dancing) end
  brain.play({ "cheer" }, 41, dancing)
  for f = 42, 50 do
    brain.at(f, dancing)
    eq(brain.scene().name, "cheer")
  end
  brain.arrive(60, { { frames = 14, room = 0, draw = function() end }, "reel" }, dancing)
  for f = 61, 73 do brain.at(f, dancing) end
  eq(brain.scene().name, "landing")
  for f = 74, 80 do brain.at(f, dancing) end
  eq(brain.scene().name, "reel")
  for f = 81, 300 do brain.at(f, dancing) end
  eq(brain.scene().name, "dance")
end)

test("something new cuts in on what it was asked to do", function()
  local brain = Brain.new()
  for f = 0, 40 do brain.at(f, context({ mood = "dance" })) end
  brain.play({ "paint" }, 41, context({ mood = "dance" }))
  for f = 42, 60 do brain.at(f, context({ mood = "sign" })) end
  eq(brain.scene().name, "sign")
end)

test("asked to just stand, it still follows its moods", function()
  local brain = Brain.new()
  brain.play({ "stand" }, 0, context({ mood = "dance" }))
  for f = 1, 40 do brain.at(f, context({ mood = "dance" })) end
  eq(brain.scene().name, "dance")
end)

test("after being spun it reels when it lands", function()
  local brain = Brain.new()
  brain.arrive(10, { { frames = 14, room = 0, draw = function() end }, "reel" }, context())
  eq(brain.scene().name, "landing")
  for f = 11, 30 do brain.at(f, context()) end
  eq(brain.scene().name, "reel")
end)

test("turns around when there is no room on the right", function()
  local brain = Brain.new()
  brain.play({ "code" }, 0, context({ right = 5, left = 300 }))
  assert(brain.at(0, context()).isFlipped)
  brain.play({ "code" }, 0, context())
  assert(not brain.at(0, context()).isFlipped)
end)

-- ── Floor ────────────────────────────────────────────────────────────────────

test("stands on a bar along the bottom, and only on that", function()
  local screen = { name = "DP-1", description = "Acme Wide 34" }
  local function height(bar) return Floor.barHeight({ bar }, screen) end
  eq(height({ position = "bottom", thickness = 34, margin_edge = 8 }), 42)
  eq(height({ position = "top", thickness = 34 }), 0)
  eq(height({ position = "bottom", thickness = 34, enabled = false }), 0)
  eq(height({ position = "bottom", thickness = 34, auto_hide = true }), 0)
  eq(height({ position = "bottom", thickness = 34, smart_auto_hide = true }), 0)
  eq(Floor.barHeight({}, screen), 0)
end)

test("a bar can be different on every monitor", function()
  local bar = {
    position = "top", thickness = 34,
    monitor = { ["DP-1"] = { position = "bottom", thickness = 50 }, ["Acme"] = { position = "bottom", thickness = 20 } },
  }
  eq(Floor.barHeight({ bar }, { name = "DP-1" }), 50)
  eq(Floor.barHeight({ bar }, { name = "DP-2", description = "Acme Wide 34" }), 20)
  eq(Floor.barHeight({ bar }, { name = "HDMI-A-1", description = "Other" }), 0)
end)

-- ── Senses ───────────────────────────────────────────────────────────────────

test("typing starts after a few keys and stops a while later", function()
  local keys = Senses.newKeys()
  for i = 0, 8 do keys.press(1, 1000 + i * 200) end
  assert(not keys.isTyping(2600))
  keys.press(1, 2800)
  assert(keys.isTyping(2800))
  assert(keys.isTyping(6800))
  assert(not keys.isTyping(6900))
  eq(keys.look(2800, 83).heat, 0)
end)
test("a quick burst is not typing", function()
  local keys = Senses.newKeys()
  for i = 1, 12 do keys.press(1, 1000 + i * 60) end
  assert(not keys.isTyping(1720))
end)
test("the presses of a batch are played one by one until the next", function()
  local keys = Senses.newKeys()
  eq(keys.look(900, 83).taps, 0)
  keys.press(4, 1000)
  for moment, taps in { [1000] = 1, [1130] = 2, [1260] = 3, [1499] = 4, [5000] = 4 } do
    eq(keys.look(moment, 83).taps, taps, "at " .. moment)
  end
  eq(keys.look(1250, 83).tapAge, 0)
  eq(keys.look(1375 + 83 * 5, 83).tapAge, 5)
  keys.press(2, 1500)
  eq(keys.look(1500, 83).taps, 5)
  eq(keys.look(1750, 83).taps, 6)
  -- Nothing flies out of the laptop ahead of its key.
  for _, spark in keys.look(1000, 83).sparks do
    assert(spark.age >= 0, "a glyph from the future")
  end
end)

test("a long streak heats up the keyboard", function()
  local keys = Senses.newKeys()
  for i = 1, 700 do keys.press(1, i * 100) end
  assert(keys.look(70000, 83).heat > 0.95)
  assert(#keys.look(70000, 83).sparks <= 9)
end)
test("the beat locks to the hits it hears", function()
  local beat = Senses.newBeat()
  for i = 1, 40 do beat.hit(1e6 + i * 500) end
  local phase = beat.at(1e6 + 41 * 500) - beat.at(1e6 + 40 * 500)
  assert(math.abs(phase - 1) < 0.02, "one hit is " .. phase .. " beats")
end)
test("what needs you comes first", function()
  eq(Senses.moodFor({ isUpdating = true, agent = "waiting", isTyping = true }), "unwrap")
  eq(Senses.moodFor({ agent = "waiting", isTyping = true, media = "video" }), "sign")
  eq(Senses.moodFor({ isTyping = true, media = "music" }), "typing")
  eq(Senses.moodFor({ media = "music", isHot = true }), "dance")
  eq(Senses.moodFor({ agent = "working", job = "cook", media = "music" }), "cook")
  eq(Senses.moodFor({ agent = "working", job = "cook", isTyping = true }), "typing")
  -- On its break it goes with whatever is on.
  eq(Senses.moodFor({ agent = "working", media = "music" }), "dance")
  eq(Senses.moodFor({}), nil)
end)

-- ── Claude Code ──────────────────────────────────────────────────────────────

test("reads what a session is up to, and nothing else", function()
  eq(Sessions.stateOf({ pid = 12, kind = "interactive", status = "busy" }), "working")
  eq(Sessions.stateOf({ pid = 12, status = "waiting" }), "waiting")
  eq(Sessions.stateOf({ pid = 12, status = "idle" }), "idle")
  -- A command of yours running in the background is not Claude at work.
  eq(Sessions.stateOf({ pid = 12, status = "shell" }), "idle")
  for _, odd in { false, "busy", { status = 4 }, {}, { status = "somethingelse" } } do
    eq(Sessions.stateOf(odd), nil, "odd one")
  end
end)

test("knows whether the process is still the same one", function()
  local stat = "812 (claude (x) y) S 1 812 812 0 -1 4194560 1 2 3 4 5 6 7 8 20 0 12 0 774411 99 1"
  assert(Sessions.isSameProcess({ pid = 812, procStart = "774411" }, stat))
  assert(Sessions.isSameProcess({ pid = 812, procStart = 774411 }, stat))
  assert(Sessions.isSameProcess({ pid = 812 }, stat))
  assert(not Sessions.isSameProcess({ pid = 812, procStart = "5" }, stat))
  assert(not Sessions.isSameProcess({ pid = 812 }, nil))
end)

test("follows several sessions at once", function()
  local watcher = Sessions.newWatcher()
  eq(watcher.look({ "idle" }, 0), nil)
  eq(watcher.look({ "idle", "working" }, 1000).state, "working")
  eq(watcher.look({ "idle", "working" }, 2000), nil)
  -- One of them needs you: that comes first, and then it goes on.
  eq(watcher.look({ "waiting", "working" }, 3000).state, "waiting")
  eq(watcher.look({ "idle", "working" }, 4000).state, "working")
  local done = watcher.look({ "idle", "idle" }, 95000)
  eq(done.state, "done")
  eq(done.seconds, 94)
  eq(watcher.look({ "idle", "idle" }, 96000), nil)
end)

test("carries on where another watcher left it", function()
  local first = Sessions.newWatcher()
  first.look({ "working" }, 1000)
  local second = Sessions.newWatcher(first.memory())
  eq(second.look({ "working" }, 2000), nil)
  local done = second.look({ "idle" }, 61000)
  eq(done.state, "done")
  eq(done.seconds, 60)
end)

test("a quick answer is no reason to celebrate, nor is closing a session", function()
  local watcher = Sessions.newWatcher()
  watcher.look({ "working" }, 0)
  eq(watcher.look({ "idle" }, 4000).state, "idle")
  watcher.look({ "working" }, 5000)
  eq(watcher.look({}, 90000).state, "idle")
end)

test("the tag tells how long it took", function()
  eq(Tag.elapsed(9), "9S")
  eq(Tag.elapsed(66), "1M 6S")
  eq(Tag.elapsed(3725), "1H 2M")
end)

test("the tag can write every word it is given, inside the sheet", function()
  local words = {}
  for _, name in Jobs.NAMES do
    for _, verb in Jobs[name].verbs do table.insert(words, verb) end
    table.insert(words, Jobs[name].past .. " FOR 12M 59S")
  end
  -- What it says of a new version of itself, in English and in Spanish.
  for _, word in { "NEW VERSION", "UNPACKING 100%", "NOW ON 10.23.45", "HAY REGALO", "ESTRENANDO 100%", "YA SOY LA 10.23.45" } do
    table.insert(words, word)
  end
  for _, word in words do
    for i = 1, #word do
      assert(word:sub(i, i) == " " or Tag.widthOf(word:sub(i, i)) > 0 and Tag.knows(word:sub(i, i)), word)
    end
    local pen = Pen.new(2, Art.INKS)
    Tag.draw(pen, word, 3, -34)
    for _, r in pen.rects do
      assert(r.x >= 0 and r.x + r.w <= Pen.SHEET.w * 2 and r.y >= 0, word .. " does not fit")
    end
  end
end)

-- The highest its head gets in an act, in units over (that is, negative) where it is standing.
local function highestHead(act)
  local pen, top = Pen.new(1, Art.INKS), 0
  for f = 0, math.min(act.frames, 700) - 1 do
    pen.clear()
    act.draw(pen, f, { look = { 0, 0 }, sparks = {}, heat = 0, taps = f, tapAge = 0, beat = f / 6, wears = {} })
    for _, r in pen.rects do
      if r.fill == Art.INKS.o and r.w >= 14 and r.h >= 6 then
        top = math.min(top, r.y - Pen.SHEET.y)
      end
    end
  end
  return top
end

test("the tag never covers its face or its hat, whatever it is doing", function()
  for _, acts in { Acts, Moods, Jobs, Gifts } do
    for name, act in acts do
      if type(act) ~= "table" or not act.draw then
        continue
      end
      local head = highestHead(act)
      for _, hat in { "none", table.unpack(Wardrobe.HATS) } do
        local pen = Pen.new(1, Art.INKS)
        Tag.draw(pen, "WORKED FOR 9S", 0, Tag.over(act, hat, -20))
        for _, r in pen.rects do
          assert(r.y >= 0, `{name} with {hat}: over the sheet`)
          assert(r.y + r.h - Pen.SHEET.y <= head - Wardrobe.heightOf(hat), `{name} with {hat}: covered`)
        end
      end
    end
  end
end)

test("near a side the tag makes room for itself", function()
  local pen = Pen.new(2, Art.INKS)
  Tag.draw(pen, "ENCHANTING", 0, -20, { left = 3, right = 400 })
  for _, r in pen.rects do
    assert(r.x / 2 - Pen.SHEET.x >= -3, "cut on the left")
  end
end)

local function player(more)
  local p = { status = "Playing", busName = "", identity = "", desktopEntry = "", title = "", artists = {}, album = "", url = "" }
  for k, v in more do
    p[k] = v
  end
  return p
end

test("tells music from video", function()
  local cases = {
    { { url = "https://www.youtube.com/watch?v=abc", identity = "Mozilla Firefox" }, "video" },
    { { url = "https://music.youtube.com/watch?v=abc" }, "music" },
    { { url = "https://www.youtube.com/watch?v=abc", artists = { "ArtistVEVO" } }, "music" },
    { { url = "https://www.youtube.com/watch?v=abc", title = "Song (Official Video)" }, "music" },
    { { identity = "Chromium", title = "How to build a shed", artists = { "Some channel" } }, "video" },
    { { identity = "Chromium", title = "Track", album = "Record" }, "music" },
    { { busName = "org.mpris.MediaPlayer2.spotify", title = "Track", album = "Record" }, "music" },
    { { identity = "mpv", url = "file:///home/me/film.mkv" }, "video" },
    { { identity = "mpv", url = "file:///home/me/song.flac" }, "music" },
    { { identity = "Lollypop" }, "music" },
    { { identity = "Spotify", status = "Paused" }, nil },
    { { url = "https://www.mixcloud.com/somebody/a-set/" }, "music" },
    { { url = "https://www.youtube.com/watch?v=abc", title = "Track", album = "Record" }, "music" },
  }
  for i, case in cases do
    eq(Media.kindOf(player(case[1])), case[2], "case " .. i)
  end
  eq(Media.kindOf(nil), nil)
end)

test("a song in a video site is still a song", function()
  local function kindOf(title, channel)
    return Media.kindOf(player({ url = "https://www.youtube.com/watch?v=abc", title = title, artists = { channel } }))
  end
  local songs = {
    { "Bad Example - Track", "Bad Example" },
    { "BAD EXAMPLE - Track", "Bad Example Oficial" },
    { "Track (Letra)", "Letras y más" },
    { "Somebody - Track (feat. Another)", "A label" },
    { "Track (Remix)", "A label" },
    { "Track (En Vivo)", "A label" },
    { "Track (Live at the Arena)", "A label" },
    { "Reggaeton Mix 2024", "DJ Somebody" },
    { "Grandes éxitos de los 80", "Recuerdos" },
    { "MÚSICA PARA ESTUDIAR", "Calma" },
    { "GRANDES ÉXITOS DE LOS 80", "Recuerdos" },
    { "Somebody || Another Music Sessions #53", "Another" },
    { "Track", "Somebody - Topic" },
  }
  for _, song in songs do
    eq(kindOf(song[1], song[2]), "music", song[1])
  end
  local videos = {
    { "How to build a shed", "Some channel" },
    { "Hero (Live Action) - Trailer", "A studio" },
    { "Física para principiantes", "Clases" },
    { "Partido completo EN VIVO", "Deportes" },
    { "A - B", "" },
    { "News - today", "Newsroom" },
    { "Cómo mejorar tu letra", "Clases" },
    { "Your first jam session, explained", "Guitar lessons" },
  }
  for _, video in videos do
    eq(kindOf(video[1], video[2]), "video", video[1])
  end
end)

test("knows the players by the names that Windows gives them", function()
  local cases = {
    { { identity = "Chrome", title = "How to build a shed", artists = { "Some channel" } }, "video" },
    { { identity = "MSEdge", title = "Track", artists = { "Somebody" }, album = "Record" }, "music" },
    { { identity = "TheBrowserCompany.Arc_ttt1ap7aakyb4!Arc", title = "A film" }, "video" },
    { { identity = "Spotify.exe", title = "Track" }, "music" },
    { { identity = "4DF9E0F8.Netflix_mcm4njqhnhss8!Netflix.App", title = "Netflix" }, "video" },
    { { identity = "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic", title = "Track" }, "music" },
    { { identity = "Microsoft.ZuneVideo_8wekyb3d8bbwe!Microsoft.ZuneVideo", title = "A film" }, "video" },
    { { identity = "mpc-hc64.exe", title = "film.mkv" }, "video" },
    { { identity = "PotPlayerMini64.exe", title = "film.mkv" }, "video" },
    { { identity = "VideoLAN.VLC_paz6r1rewnh0a!App", title = "Track", album = "Record" }, "music" },
  }
  for i, case in cases do
    eq(Media.kindOf(player(case[1])), case[2], "case " .. i)
  end
end)

-- ── Versions ─────────────────────────────────────────────────────────────────

test("compares versions as numbers, and does not take anything else for one", function()
  assert(Release.isNewer("1.10.0", "1.9.9"))
  assert(Release.isNewer("2.0.0", "1.99.99"))
  assert(not Release.isNewer("1.2.0", "1.2.0"))
  assert(not Release.isNewer("1.2.0", "1.10.0"))
  for _, odd in { "1.3.0-dev", "1.3", "v1.3.0", "1.3.0.1", "", "99999999999999.0.0", 2, false } do
    assert(not Release.isNewer(odd, "1.2.0") and not Release.isNewer("1.2.0", odd), tostring(odd))
  end
end)

test("reads the version of the plugin, and not that of anything inside of it", function()
  local found = Release.read('id = "x"\r\nversion      = "1.3.0"\r\nplugin_api   = 52\r\ntags = ["a"]\r\n[[setting]]\r\nversion = "9.9.9"\r\n')
  eq(found.version, "1.3.0")
  eq(found.api, 52)
  eq(Release.read('min_version = "1.3.0"\nplugin_api = 52'), nil)
  eq(Release.read('[x]\nversion = "1.3.0"\nplugin_api = 52'), nil)
  eq(Release.read('version = "1.3.0"'), nil, "without its API")
end)

test("finds the source it came from, however its address is written", function()
  local dir = "/home/me/.local/state/noctalia/plugins/materialized/my pet/desk-buddy"
  local function from(location, kind)
    return Release.sourceOf(dir, { source = { { name = "my pet", kind = kind or "git", location = location } } })
  end
  for _, address in {
    "https://github.com/ItsDevMacB/Desktop-Mascot-Companion", "https://github.com/itsdevmacb/desktop-mascot-companion.git/",
    "git@github.com:ItsDevMacB/Desktop-Mascot-Companion.git",
  } do
    eq(from(address), "my pet", address)
  end
  eq(from("https://github.com/noctalia-dev/community-plugins"), nil)
  eq(from("/x/Desktop-Mascot-Companion", "path"), nil)
  eq(Release.sourceOf("/x/desk-buddy", { source = {} }), nil)
  eq(Release.sourceOf(nil, nil), nil)
end)

print(`{passed} passed, {failed} failed`)
if failed > 0 then
  error("tests failed")
end
