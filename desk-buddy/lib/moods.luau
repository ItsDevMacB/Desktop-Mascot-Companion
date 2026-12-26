--!nonstrict
-- Open-ended acts that last as long as something is going on: typing, music, video, sleep.
--
-- Same shape as an act (see acts.luau), plus `outro`: the name of the act that closes it.
-- They read a few more things from `around`:
--   taps      number   how many key presses so far
--   tapAge    number   frames since the last one
--   sparks    { { n, age } }  glyphs currently flying out of the laptop
--   heat      0..1     how long the current typing streak is
--   isLate    boolean  the small hours

local Acts = require("./acts.luau")
local Art = require("./art.luau")

local body, flicker, isIn, stride, scatter = Acts.body, Acts.flicker, Acts.isIn, Acts.stride, Acts.scatter

local Moods = {}

local function mood(room, outro, draw)
  return { frames = math.huge, room = room, outro = outro, draw = draw }
end

-- ── Typing: it types along, at your pace ─────────────────────────────────────

local function drawSmoke(pen, f, heat)
  for i = 0, 3 do
    local age = (f + i * 5) % 20
    pen.within({ fade = (1 - age / 20) * 0.7 * heat }, function()
      local size = 2 + math.floor(age / 7)
      pen.box(46 + math.sin(age * 0.5 + i) * 3, 6 - age * 1.3, size, size, "g")
    end)
  end
end

Moods.typing = mood(28, "submit", function(pen, f, around)
  local open = 6
  if f < 2 then
    return body(pen, around, {})
  end
  pen.within({ y = math.min(0, (f - 4) * 8) }, function()
    Acts.drawLaptop(pen, if f < open - 1 then 0 elseif f < open then 1 else 2)
  end)
  local age = around.tapAge or 99
  local isTapping = f > open and age < 3
  local isThinking = f > open and age > 14
  local isLeft = (around.taps or 0) % 2 == 0
  local heat = around.heat or 0
  local arms = { 1, 1 }
  if isTapping then
    arms = if isLeft then { 4, 0 } else { 0, 4 }
  elseif isThinking then
    -- A paw to the chin while the next line comes.
    arms = { 1, -3 }
  end
  for _, spark in around.sparks or {} do
    Acts.drawGlyph(pen, spark.n, spark.age)
  end
  body(pen, around, {
    isTurned = true,
    y = if isTapping then 1 else 0,
    arms = arms,
    look = if isThinking then { -1, -1 } else { 0, 1 },
    eyes = if f % 47 < 2 then "shut" elseif heat > 0.75 and not isThinking then "fierce" else "open",
  })
  if heat > 0.45 then
    drawSmoke(pen, f, heat)
  end
  if heat > 0.9 then
    -- The keyboard is on fire.
    pen.art(Art.FIRE[f // 2 % 3 + 1], 34, 14, 2)
  end
end)

-- ── Music: four routines, a new one every sixteen beats ──────────────────────

local function drawNotes(pen, beat)
  for back = 0, 2 do
    local turn = math.floor(beat / 2) - back
    local age = beat - turn * 2
    if turn >= 0 and age <= 4 then
      pen.within({ fade = if age < 3 then 1 else 0.5, y = -age * 7, x = math.sin(age * 3) * 2 }, function()
        pen.float(Art.NOTES[turn % 2 + 1], if turn % 2 == 1 then -16 else 40, -2, 2)
      end)
    end
  end
end

local STEPS = {}

-- Sways and raises an arm on every beat.
function STEPS.sway(pen, around, beat, isEven, isDown)
  pen.within({ x = if isEven then -2 else 2 }, function()
    body(pen, around, {
      hasPhones = true,
      y = if isDown then 2 else 0,
      arms = if isEven then { -7, 1 } else { 1, -7 },
      legs = if isEven then { 0, 0, 0, 3 } else { 3, 0, 0, 0 },
      eyes = if math.floor(beat / 8) % 2 == 1 then "shut" else "happy",
    })
  end)
end

-- Hops with both arms up.
function STEPS.hop(pen, around, beat, isEven)
  local up = math.sin((beat % 1) * math.pi) * 9
  pen.within({ y = -up }, function()
    body(pen, around, {
      hasPhones = true,
      y = if up < 2 then 3 else 0,
      arms = if up < 2 then { 0, 0 } else { -8, -8 },
      legs = if up < 2 then { 0, 0, 0, 0 } else { 2, 1, 1, 2 },
      eyes = if isEven then "happy" else "shut",
    })
  end)
end

-- Turns to one side and the other, pointing.
function STEPS.point(pen, around, _beat, isEven, isDown)
  pen.within({ isFlipped = not isEven }, function()
    body(pen, around, {
      hasPhones = true,
      isTurned = true,
      y = if isDown then 2 else 0,
      arms = if isDown then { -9, 3 } else { -4, 0 },
      legs = if isDown then { 0, 0, 3, 0 } else { 0, 0, 0, 0 },
      eyes = "happy",
    })
  end)
end

-- Looks one way and slides the other.
function STEPS.moonwalk(pen, around, beat)
  local lap = (beat % 16) / 8
  local isBack = lap >= 1
  local slide = if isBack then 2 - lap else lap
  pen.within({ x = 10 - slide * 20 }, function()
    pen.within({ isFlipped = isBack }, function()
      body(pen, around, {
        hasPhones = true,
        isTurned = true,
        legs = if math.floor(beat * 2) % 2 == 0 then { 2, 0, 0, 2 } else { 0, 2, 2, 0 },
        arms = { 0, -2 },
        eyes = "shut",
      })
    end)
  end)
end

local SET = { STEPS.sway, STEPS.point, STEPS.hop, STEPS.moonwalk }

Moods.dance = mood(24, nil, function(pen, f, around)
  local beat = around.beat or f / 7
  drawNotes(pen, beat)
  local step = SET[math.floor(beat / 16) % #SET + 1]
  step(pen, around, beat, math.floor(beat) % 2 == 0, beat % 1 < 0.4)
end)
Moods.dance.lift = 9

-- ── Video: 3D glasses and popcorn ────────────────────────────────────────────

-- One bite every BITE frames; every REEL frames something happens on screen.
local BITE, REEL = 34, 300

Moods.watch = mood(16, "wave", function(pen, f, around)
  local scene = f % REEL
  local isGasping = isIn(scene, 150, 168)
  local isLaughing = isIn(scene, 236, 262)
  local bite = f % BITE
  local isReaching = bite < 8
  local isEating = isIn(bite, 8, 16)
  local jump = if isGasping then math.max(0, 6 - math.abs(scene - 153) * 2) else 0
  -- What a scene: its glasses jump off its face, and land back where they were.
  local pop = if isGasping then math.sin((scene - 150) / 18 * math.pi) * -15 else 0
  local shake = if isLaughing then flicker(f, 2) else 0
  local sink = if isLaughing then shake * 2 elseif isEating then flicker(f, 2) else 0
  -- The light of the screen on its face.
  local glow = if scatter(f // 5) > 0.5 then "s" else "w"
  pen.within({ y = -jump }, function()
    body(pen, around, {
      isSitting = true,
      hasPhones = false,
      hasGlasses = true,
      y = sink,
      arms = {
        if isGasping then -8 elseif isLaughing then 3 - shake * 5 else 3,
        if isGasping then -8 elseif isEating then -1 elseif isReaching then 2 else 3,
      },
      eyes = if isGasping then "wide" else "open",
      isBlushing = isLaughing,
    })
    pen.glaze(6, 5 + sink, 24, 18, glow, 0.1 + scatter(f // 5) * 0.12)
    local drop = if f < 8 then (f - 8) * 4 else 0
    pen.art(Art.GLASSES_3D, 6, 6 + drop + pop + shake * 2, 3)
    if isLaughing then
      -- It laughs until it cries.
      for side = -1, 1, 2 do
        local age = (f + side) % 8
        pen.box(17 + side * (13 + age * 1.6), 12 + age * age * 0.25, 2, 2, "s")
      end
    end
  end)
  pen.art(Art.POPCORN, 32, 12, 2)
  if isReaching and bite > 4 then
    pen.box(33, 9, 2, 2, "w")
  elseif isIn(bite, 8, 11) then
    pen.box(29 - (bite - 8) * 4, 14, 2, 2, "w")
  elseif isIn(bite, 11, 16) then
    -- Gone. Only the crumbs know how.
    pen.box(16, 16 + (bite - 11) * 1.5, 1, 1, "w")
    pen.box(20, 15 + (bite - 11) * 1.8, 1, 1, "y")
  end
  if isGasping then
    -- There goes the popcorn.
    local t = scene - 150
    for i = 0, 6 do
      local vx, vy = (scatter(i) - 0.4) * 2.4, 3.2 + scatter(i + 9) * 2
      local y = 10 - vy * t + 0.28 * t * t
      if y < 24 then
        pen.box(37 + vx * t, y, 2, 2, if i % 2 == 0 then "w" else "y")
      end
    end
  end
end)

-- ── Rest ─────────────────────────────────────────────────────────────────────

Moods.sleep = mood(14, nil, function(pen, f, around)
  local sink = if f % 34 >= 17 then 1 else 0
  body(pen, around, { isSitting = true, eyes = "shut", arms = { 3, 3 }, y = sink, hasHat = around.isLate })
  if around.isLate then
    pen.art(Art.NIGHTCAP, 5, -6 + sink, 3)
  end
  for age = f % 20, math.min(f, 39), 20 do
    pen.within({ x = age * 0.3, y = -age * 0.6, fade = if age < 34 then 1 else 0.5 }, function()
      pen.float(Art.ZED, 31, -6, if age < 12 then 1 else 2)
    end)
  end
end)
-- It sleeps for as long as you are away, so it had better sleep cheaply.
Moods.sleep.every = 4

-- ── Your coding assistant ────────────────────────────────────────────────────

-- It is working: a thought bubble fills up. For its other jobs, see jobs.luau.
Moods.think = mood(26, nil, function(pen, f, around)
  local isTurned = f % 96 >= 48
  pen.within({ isFlipped = isTurned }, function()
    body(pen, around, {
      isTurned = true,
      y = flicker(f, 10),
      arms = { 1, -3 },
      look = { 0, -1 },
      eyes = if f % 43 < 2 then "shut" else "open",
    })
  end)
  if f > 3 then
    pen.box(31, -7, 2, 2, "w")
  end
  if f > 5 then
    pen.box(34, -12, 3, 3, "w")
  end
  if f > 7 then
    pen.box(34, -28, 22, 13, "w")
    pen.box(32, -26, 26, 9, "w")
    for i = 0, 2 do
      local isOn = math.floor(f / 5) % 4 > i
      pen.box(37 + i * 6, -23 - (if isOn then flicker(f + i * 2, 3) else 0), 3, 3, if isOn then "o" else "z")
    end
  end
end)

Moods.think.verbs, Moods.think.top = { "THINKING", "PONDERING", "MUSING", "COGITATING" }, -38
Moods.think.past = "PONDERED"

-- It needs you: a sign, and a hop now and then so you notice.
Moods.sign = mood(18, "leap", function(pen, f, around)
  local lap = f % 26
  local up = if lap < 7 then math.sin(lap / 7 * math.pi) * 8 else 0
  local tilt = flicker(f, 6)
  pen.within({ y = -up }, function()
    pen.box(33, -12, 2, 24, "n")
    pen.box(24 + tilt, -32, 20, 21, "d")
    pen.box(24 + tilt, -33, 20, 20, "c")
    pen.art(Art.BANG, 32 + tilt, -30, 3)
    body(pen, around, {
      arms = { if up > 1 then -8 else 0, -4 },
      legs = if up > 1 then { 2, 1, 1, 2 } else { 0, 0, 0, 0 },
      eyes = if f % 52 < 26 then "wide" else "open",
    })
  end)
end)
Moods.sign.lift = 8

-- ── The computer is having a hard time ───────────────────────────────────────

Moods.swelter = mood(16, nil, function(pen, f, around)
  local sway = flicker(f, 3)
  body(pen, around, {
    y = 1 + flicker(f, 6),
    arms = { 3, -2 - sway * 3 },
    eyes = if f % 60 < 40 then "shut" else "open",
    isBlushing = true,
  })
  pen.art(Art.FAN, 28 - sway * 3, -7 - sway * 3, 2)
  for i = 0, 1 do
    local age = (f + i * 11) % 22
    pen.within({ fade = 1 - age / 26 }, function()
      pen.box(if i == 0 then 4 else 30, 1 + age * 0.8, 2, 3, "s")
    end)
  end
end)

-- Running out of battery, and so is it. `room` and a fixed length: it is a reminder, not a state.
Moods.faint = {
  frames = 90,
  room = 14,
  draw = function(pen, f, around)
    local isDown = isIn(f, 14, 80)
    body(pen, around, {
      isSitting = isDown,
      y = if isDown then flicker(f, 12) else math.min(4, f // 3),
      arms = { 3, 3 },
      eyes = if f % 24 < 15 then "shut" else "open",
      look = { 0, 1 },
      legs = if f < 14 then stride(f // 2) else { 0, 0, 0, 0 },
    })
    pen.within({ fade = math.min(1, f / 6, (90 - f) / 6) }, function()
      pen.art(if flicker(f, 6) == 0 then Art.BATTERY else Art.BATTERY_EMPTY, 10, -16, 2)
    end)
  end,
}

return Moods
