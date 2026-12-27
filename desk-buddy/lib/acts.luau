--!nonstrict
-- Short acts it performs on the spot, drawn frame by frame at 12 fps. They all start and end
-- standing, so any of them can follow any other. The creature has no mouth: what others would say
-- with it, it says with its eyes, its arms and the way it moves.
--
-- An act is { frames, room, draw(pen, f, around) }: how long it lasts, how many units it needs on
-- its right side, and how to paint frame `f`. Those that leave the ground also say how far, in
-- `lift`. `around` describes what is going on:
--   look    { x, y }  where the pointer is, or where it feels like looking
--   beat    number?   position in the music, in beats; nil without music
--   wears   { hat, glasses }  what it has on (see wardrobe.luau); a pose with `hasHat` or
--           `hasGlasses` takes it off, because the act brings its own

local Art = require("./art.luau")
local Body = require("./body.luau")
local Wardrobe = require("./wardrobe.luau")

local Acts = {}

Acts.FPS = 12

local STILL = { 0, 0, 0, 0 }

local function body(pen, around, pose)
  if pose.hasPhones == nil then
    pose.hasPhones = around.beat ~= nil
  end
  Body.draw(pen, pose)
  if around.wears then
    Wardrobe.draw(pen, around.wears, pose)
  end
end

-- Alternates between 0 and 1 every few frames.
local function flicker(f, every)
  return math.floor(f / every) % 2
end

local function isIn(f, from, to)
  return f >= from and f < to
end

-- Little steps: lifts the legs two by two.
local function stride(f)
  return if flicker(f, 2) == 1 then { 3, 0, 3, 0 } else { 0, 3, 0, 3 }
end

-- A repeatable 0..1 value for particle `n`, so a frame always looks the same.
local function scatter(n)
  local v = math.sin(n * 127.1 + 11.7) * 43758.5453
  return v - math.floor(v)
end

Acts.body, Acts.flicker, Acts.isIn, Acts.stride, Acts.scatter = body, flicker, isIn, stride, scatter

local function act(frames, room, draw)
  return { frames = frames, room = room, draw = draw }
end

Acts.stand = act(math.huge, 0, function(pen, f, around)
  body(pen, around, {
    y = if f % 30 >= 15 then 1 else 0,
    eyes = if f % 58 < 2 then "shut" else "open",
    look = around.look,
  })
end)
-- Frames between two looks at it: standing around takes fewer.
Acts.stand.every = 2

Acts.wave = act(24, 2, function(pen, f, around)
  local isWaving = isIn(f, 2, 21)
  local right = if isWaving then -6 - flicker(f, 3) * 4 else -3
  body(pen, around, { y = flicker(f, 3), arms = { 0, right }, eyes = if isWaving then "happy" else "open" })
end)

-- ── Laptop ───────────────────────────────────────────────────────────────────

-- Seen from the side. lid: 0 closed, 1 half open, 2 open with the screen on.
function Acts.drawLaptop(pen, lid)
  pen.box(34, 22, 11, 2, "h")
  if lid == 0 then
    return pen.box(34, 20, 11, 2, "g")
  end
  local lean = if lid == 1 then -2 else 2
  for i = 0, 3 do
    pen.box(43 + i * lean, 19 - i * 3, 4, 3, "g")
  end
  if lid == 2 then
    for i = 0, 3 do
      pen.box(42 + i * lean, 19 - i * 3, 2, 3, "s")
    end
  end
end

-- One typed glyph, `age` frames after it left the screen.
function Acts.drawGlyph(pen, n, age)
  if age < 0 or age >= 22 then
    return
  end
  pen.within({ x = math.round(age * 0.4), y = -age, fade = if age < 18 then 1 else 0.55 }, function()
    pen.art(Art.GLYPHS[n % #Art.GLYPHS + 1], 45 + (n % 3) * 4, 2, 2)
  end)
end

local CODE_ENTER = 86

Acts.code = act(112, 28, function(pen, f, around)
  -- Types, hits Enter with gusto and gets its check mark.
  local open, enter, close = 8, CODE_ENTER, 98
  if f < 3 or f >= close + 4 then
    if f < 3 then
      return body(pen, around, {})
    end
    return body(pen, around, { arms = { -7, -7 }, eyes = "happy", y = flicker(f, 3) })
  end
  local isTyping = isIn(f, open + 2, enter)
  local lid = if f < open - 1 or f > close + 1 then 0 elseif f < open or f > close then 1 else 2
  local tap = flicker(f, 2) * 2
  local press = if f == enter then -5 elseif isIn(f, enter + 1, enter + 4) then 4 else 1
  pen.within({ y = math.min(0, (f - 5) * 7) }, function()
    Acts.drawLaptop(pen, lid)
  end)
  if isTyping then
    local t = f - open - 2
    for age = t % 8, math.min(t, 21), 8 do
      Acts.drawGlyph(pen, (t - age) // 8, age)
    end
  end
  body(pen, around, {
    isTurned = true,
    y = if isTyping then flicker(f, 6) else 0,
    arms = if isTyping then { 3 - tap, 2 + tap } else { 2, press },
    look = { 0, if f > enter then 0 else 1 },
    eyes = if f > enter + 1 then "happy" elseif f % 41 < 2 then "shut" else "open",
  })
  if f > enter + 1 then
    pen.art(Art.CHECK, 43, 2 - math.min(6, f - enter), 2)
  end
end)

-- The end of `code` on its own: Enter, check mark, lid down, proud.
Acts.submit = act(Acts.code.frames - CODE_ENTER, 28, function(pen, f, around)
  Acts.code.draw(pen, CODE_ENTER + f, around)
end)

-- ── Hobbies ──────────────────────────────────────────────────────────────────

-- How high the brush is on each column of the cloud.
local STROKES = { 0, -3, -6, -8, -9, -8, -9, -8, -6, -4, -3, -1 }

Acts.paint = act(92, 42, function(pen, f, around)
  -- Puts its beret on, paints a cloud column by column and lets the wind take it.
  local start, pace, back = 8, 4, 66
  local column = math.floor((f - start) / pace)
  local done = start + #STROKES * pace
  local isPainting = isIn(f, start, done)
  local walked = if f < back then math.clamp(column, 0, 11) * 2 else math.max(0, 22 - (f - back) * 2)
  local drift = math.max(0, f - done - 6)
  if drift < 24 and column >= 0 then
    local rows = {}
    for i, row in Art.CLOUD do
      rows[i] = row:sub(1, column + 1)
    end
    pen.within({ x = drift * 0.7, y = -drift, fade = if drift < 14 then 1 else 0.5 }, function()
      pen.art(rows, 41, -9, 2)
    end)
  end
  local arm = if isPainting then STROKES[column + 1] + flicker(f, 1) * 3 elseif f < done then 0 else -7
  local isWalking = isPainting or isIn(f, back, back + 11)
  pen.within({ x = walked }, function()
    if isIn(f, 5, back) then
      pen.art(Art.BRUSH, 34, arm - 3, 2)
    end
    body(pen, around, {
      arms = { if isIn(f, done, back) then -7 else 0, if f < back then arm else 0 },
      legs = if isWalking then stride(f) else STILL,
      eyes = if isIn(f, done, back + 11) then "happy" else "open",
      look = if isPainting then { 2, -1 } else { 0, 0 },
      hasHat = true,
      isBlushing = isIn(f, done, back),
    })
    local hat = if f < 4 then (f - 4) * 6 elseif f > 87 then (87 - f) * 5 else 0
    pen.art(Art.BERET, 5, -8 + hat, 3)
  end)
end)

Acts.coffee = act(78, 12, function(pen, f, around)
  local isSipping = isIn(f, 22, 34) or isIn(f, 50, 60)
  local isNear = isSipping or f == 21 or f == 34 or f == 49 or f == 60
  local isGlad = isIn(f, 36, 48) or isIn(f, 62, 74)
  local x, y = 31, math.max(0, 4 - f) * 3 + (if f > 74 then (f - 74) * 4 else 0) - 1
  if isSipping then
    x, y = 20, 5
  elseif isNear then
    x, y = 26, 2
  end
  body(pen, around, {
    y = if isGlad then flicker(f, 4) else 0,
    arms = { 0, if isSipping then 2 else -1 },
    eyes = if isSipping then "shut" elseif isGlad then "happy" else "open",
    look = { 1, 1 },
    isBlushing = isGlad,
  })
  pen.art(Art.MUG, x, y, 2)
  if isNear then
    return
  end
  for i = 0, 2 do
    pen.box(x + 2 + i * 3, y - 4 - ((f + i * 3) % 9) * 0.7, 1, 2, "w")
  end
end)

-- By day: its sunglasses come down.
Acts.sun = act(66, 2, function(pen, f, around)
  local drop = if f < 12 then (f - 11) * 3 else 0
  local lift = if f > 58 then (58 - f) * 3 else 0
  local isCool = isIn(f, 14, 58)
  local bob = if isCool then flicker(f, 6) else 0
  body(pen, around, { y = bob, arms = if isCool then { 3, -7 } else { 0, 0 }, hasGlasses = true })
  pen.within({ y = bob }, function()
    pen.art(Art.SHADES, 6, 2 + drop + lift, 3)
    -- The glint crosses both lenses.
    local at = (f - 16) * 2
    if isIn(at, 0, 22) then
      pen.box(7 + at, 5, 2, 2, "w")
    else
      pen.box(8, 5 + drop + lift, 2, 1, "h")
    end
  end)
end)

-- By night: it takes its spyglass out and catches a shooting star.
Acts.stars = act(74, 36, function(pen, f, around)
  local shot, glad = 36, 48
  if isIn(f, 6, glad + 8) then
    if f % 10 < 6 then
      pen.art(Art.STAR, 56, -36, 1)
    else
      pen.box(58, -34, 1, 1, "y")
    end
  end
  local fall = f - shot
  if isIn(fall, 0, 11) then
    local x, y = 66 - fall * 6, -46 + fall * 3
    pen.line(x + 14, y - 7, x, y, "s")
    pen.line(x + 6, y - 3, x, y, "w")
    pen.box(x - 1, y - 1, 3, 3, "y")
  end
  if f < 3 or f >= glad then
    local isGlad = isIn(f, glad, 70)
    return body(pen, around, {
      arms = if isGlad then { -7, -7 } else { 0, 0 },
      eyes = if isGlad then "happy" else "open",
      y = if isGlad then flicker(f, 3) else 0,
    })
  end
  body(pen, around, { isTurned = true, arms = { -3, -4 }, look = { 0, -1 } })
  pen.art(Art.SPYGLASS, 28, -5 + math.max(0, 6 - f) * 2, 2)
end)

-- Sits on the edge of the screen and fishes for bugs. It usually catches one.
Acts.fish = act(158, 34, function(pen, f, around)
  local nibble, pull, caught, leave, gone = 62, 78, 90, 122, 146
  if f < 4 or f >= gone + 6 then
    return body(pen, around, {})
  end
  local isTense = isIn(f, nibble, pull)
  local jerk = if isTense then flicker(f, 2) * 2 else 0
  local tip = if isIn(f, pull, caught) then -12 else -7 + jerk
  if f < leave then
    -- The rod, then the line over the edge of the screen.
    pen.line(32, 11, 54, tip, "n")
    local hook = if f < pull then 34 elseif f < caught then 34 - (f - pull) * 3 else 0
    pen.box(54, tip, 1, math.max(1, hook - tip), "w")
    if f >= pull then
      pen.art(Art.BUG, 50 + flicker(f, 2), hook, 2)
    elseif not isTense then
      pen.box(52, 22 + flicker(f, 8), 5, 3, "r")
    end
  else
    -- It lets the bug go, and the bug does not stay for the picture.
    local t = f - leave
    pen.within({ x = t * 0.9, y = -t * 1.4 + math.sin(t) * 2, fade = 1 - math.max(0, t - 16) / 8 }, function()
      pen.art(Art.BUG, 50, 0, 2)
    end)
  end
  body(pen, around, {
    isSitting = f < pull,
    y = if isIn(f, caught, gone) then flicker(f, 3) else 0,
    arms = if f < caught then { 2, if f < pull then 1 else -5 } elseif f < leave then { -7, -3 } else { 0, -7 },
    eyes = if isTense then "wide" elseif isIn(f, caught, gone) then "happy" elseif f % 37 < 2 then "shut" else "open",
    look = if f < caught then { 2, 1 } else { 1, 0 },
    isBlushing = isIn(f, caught, gone),
  })
end)

-- A butterfly lands on its head, and it holds that sneeze for as long as it can.
Acts.butterfly = act(122, 30, function(pen, f, around)
  local lands, sneeze, over = 48, 82, 110
  local x, y
  if f < lands then
    local t = f / lands
    x = 56 - 41 * t + math.sin(f * 0.45) * 6 * (1 - t)
    y = -44 + 34 * t + math.sin(f * 0.8) * 4 * (1 - t)
  elseif f < sneeze then
    x, y = 15, -9
  else
    local t = f - sneeze
    x, y = 15 + t * 2.2, -9 - t * 1.8 + math.sin(t * 0.9) * 3
  end
  local isBuilding = isIn(f, sneeze - 14, sneeze)
  local isOut = isIn(f, sneeze, sneeze + 5)
  body(pen, around, {
    y = if isOut then 4 elseif isBuilding then -math.floor((f - sneeze + 14) / 5) else 0,
    arms = if isOut then { 4, 4 } elseif isBuilding then { -2, -2 } else { 0, 0 },
    eyes = if isOut or isBuilding then "shut" elseif f > sneeze + 8 then "happy" else "open",
    look = if f < lands then { if x > 24 then 2 else 0, -1 } else { 0, -2 },
    isBlushing = f > lands,
  })
  if isOut then
    for i = 0, 5 do
      local t = f - sneeze + 1
      pen.box(17 + (i - 2.5) * t * 1.6, 12 + scatter(i) * 6, 2, 1, "w")
    end
  end
  if f < over then
    local isFlapping = f < lands or f >= sneeze
    local wing = if isFlapping then flicker(f, 1) else flicker(f, 7)
    pen.within({ fade = 1 - math.max(0, f - over + 10) / 10 }, function()
      pen.art(Art.BUTTERFLY[wing + 1], x, y, 1.5)
    end)
  end
end)

-- A good stretch: up on its toes, arms as high as they go, shaking, and all the way down again.
Acts.stretch = act(48, 2, function(pen, f, around)
  local up, down, over = 6, 32, 42
  local isUp = isIn(f, up, down)
  local reach = if isUp then math.min(10, (f - up) * 1.5) else 0
  -- At the very top it trembles.
  local tremble = if isIn(f, up + 8, down) then flicker(f, 1) else 0
  body(pen, around, {
    y = if isUp then -2 elseif f < up then 2 elseif f < over then 2 - flicker(f, 5) else 0,
    arms = if isUp then { tremble - reach, 1 - tremble - reach } elseif f < up then { 3, 3 } else { 2, 2 },
    eyes = if f < over then "shut" else "open",
  })
  if isIn(f, down - 6, over) then
    -- So good that it brings a tear to its eye.
    pen.box(29, 6 + (f - down + 6) * 0.6, 2, 2, "s")
  end
end)

local BOLT = { "..yy", ".yy.", "yyyy", ".yy.", "yy.." }

-- You plugged the computer in, so it plugs itself in too.
Acts.charge = act(92, 30, function(pen, f, around)
  local plugged, full, over = 14, 66, 84
  -- The cable crawls in from the side, plug first.
  local tip = if f < plugged then 62 - f / plugged * 28 elseif f < over then 34 else 34 + (f - over) * 4
  pen.line(math.round(tip) + 12, 21, 72, 21, "h")
  pen.line(math.round(tip) + 8, 13, math.round(tip) + 12, 21, "h")
  pen.box(tip + 3, 10, 6, 6, "g")
  pen.box(tip, 11, 3, 1, "y")
  pen.box(tip, 14, 3, 1, "y")
  local isZapped = isIn(f, plugged, plugged + 8)
  local isFilling = isIn(f, plugged, over)
  if isIn(f, plugged, full) and f % 9 < 4 then
    -- Sparks, on one side and then on the other.
    local isLeft = f % 18 < 9
    pen.art(BOLT, if isLeft then -12 else 38, -9 + scatter(f // 9) * 8, 2)
  end
  pen.within({ x = if isZapped then flicker(f, 1) * 2 - 1 else 0 }, function()
    body(pen, around, {
      y = if isIn(f, full, over) then flicker(f, 3) * 2 elseif isFilling then flicker(f, 6) else 0,
      arms = if isZapped then { -9, -9 } elseif isIn(f, full, over) then { -7, -7 } else { 0, 0 },
      eyes = if isZapped then "wide" elseif isFilling then "happy" else "open",
      look = if f < plugged then { 2, 0 } else { 0, 0 },
      isBlushing = isIn(f, plugged + 8, over),
    })
  end)
  if isIn(f, plugged + 4, over) then
    local bars = math.clamp((f - plugged) // 13, 0, 4)
    pen.art(Art.BATTERY_EMPTY, 10, -24, 2)
    for i = 0, bars - 1 do
      pen.box(12.5 + i * 2.5, -21.5, 2, 3, "v")
    end
  end
end)

-- ── Feelings ─────────────────────────────────────────────────────────────────

local LEAP = { 0, 0, 7, 12, 15, 17, 17, 15, 12, 7, 0, 0, 0, 0 }

local function drawLeap(pen, f, around, pose)
  local up = LEAP[f + 1] or 0
  local isLow = f < 2 or isIn(f, 10, 12)
  pose.y = if isLow then 3 else 0
  pose.arms = pose.arms or (if up > 0 then { -8, -8 } else { 0, 0 })
  pen.within({ y = -up }, function()
    body(pen, around, pose)
  end)
end

Acts.drawLeap = drawLeap

Acts.leap = act(#LEAP, 0, function(pen, f, around)
  drawLeap(pen, f, around, { eyes = if f < 11 then "happy" else "open" })
end)

-- Woken up all of a sudden.
Acts.startle = act(#LEAP + 6, 0, function(pen, f, around)
  drawLeap(pen, f, around, { eyes = if f < 16 then "wide" else "open" })
  if f < 12 then
    pen.art(Art.BANG, 40, -8 - (LEAP[f + 1] or 0), 2)
  end
end)

local function drawHeart(pen, x, y, size)
  pen.art(Art.HEART, x - 3.5 * size, y - 3.5 * size, size)
end

Acts.love = act(58, 10, function(pen, f, around)
  local glad = { arms = { -8, -8 }, eyes = "happy", isBlushing = true }
  if f < #LEAP then
    drawLeap(pen, f, around, glad)
  elseif f < 52 then
    glad.y = flicker(f, 4)
    body(pen, around, glad)
  else
    body(pen, around, {})
  end
  if f < 4 then
    return
  end
  local age = f - 4
  local size = if age < 2 then age + 1 elseif age < 4 or age % 9 < 2 then 3.4 else 3
  local away = math.max(0, f - 48)
  pen.within({ y = -away * 1.6, fade = 1 - away / 11 }, function()
    drawHeart(pen, 18, -20, size)
  end)
  for i, side in { -3, -1.6, 1.6, 3, 2.2 } do
    local old = age - 2 - (i - 1) * 5
    if isIn(old, 0, 20) then
      pen.within({ fade = if old < 12 then 1 else 0.5 }, function()
        drawHeart(pen, 18 + side * (6 + old * 0.35), -12 - old * 1.3, 1)
      end)
    end
  end
end)

local CONFETTI = { "r", "y", "v", "s", "p", "f" }

-- Something went well: two leaps under a shower of confetti.
Acts.cheer = act(66, 14, function(pen, f, around)
  local glad = { arms = { -8, -8 }, eyes = "happy", isBlushing = true }
  if f < #LEAP * 2 then
    drawLeap(pen, f % #LEAP, around, glad)
  elseif f < 60 then
    glad.y = flicker(f, 3)
    body(pen, around, glad)
  else
    body(pen, around, {})
  end
  for i = 0, 25 do
    local age = f - 3 - scatter(i) * 18
    local fall = age * (1.4 + scatter(i + 40) * 0.8)
    if age > 0 and fall < 72 then
      local x = 18 + (scatter(i + 80) - 0.5) * 84 + math.sin(age * 0.5 + i) * 3
      pen.box(x, -48 + fall, 2, if flicker(age + i, 3) == 1 then 1 else 2, CONFETTI[i % #CONFETTI + 1])
    end
  end
end)

-- They all jump this high. Whatever hangs over its head has to stay clear.
for _, name in { "leap", "startle", "love", "cheer" } do
  Acts[name].lift = math.max(table.unpack(LEAP))
end

-- Something went wrong: it gets a rain cloud of its own.
Acts.gloom = act(84, 4, function(pen, f, around)
  local fade = math.min(1, f / 8, (84 - f) / 8)
  body(pen, around, {
    isSitting = isIn(f, 6, 76),
    arms = { 3, 3 },
    eyes = if f % 30 > 26 then "shut" else "open",
    look = { 0, 1 },
  })
  pen.within({ x = math.sin(f * 0.12) * 2, fade = fade }, function()
    pen.art(Art.CLOUD, 6, -24, 2, "h")
    pen.art(Art.CLOUD_TOP, 6, -24, 2, "g")
    for i = 0, 5 do
      local t = (f + i * 5) % 12
      pen.box(9 + i * 4, -11 + t * 1.7, 1, 3, "s")
    end
  end)
end)

local function drawOrbit(pen, f)
  for i = 0, 2 do
    local turn = f * 0.42 + i * math.pi * 2 / 3
    pen.art(Art.STAR, 15.5 + math.cos(turn) * 17, -9 + math.sin(turn) * 4, 1)
  end
end
Acts.drawOrbit = drawOrbit

-- Poked too much: it sees stars.
Acts.dizzy = act(40, 6, function(pen, f, around)
  local isOver = f > 34
  pen.within({ x = if isOver then 0 else math.round(math.sin(f * 0.7) * 3) }, function()
    body(pen, around, { eyes = if isOver then "open" else "dizzy", arms = { 2, 2 }, y = flicker(f, 4) })
  end)
  if not isOver then
    drawOrbit(pen, f)
  end
end)

-- Spun around until its legs gave up: it staggers, sits down, and shakes it off.
Acts.reel = act(112, 14, function(pen, f, around)
  local sits, shakes, over = 48, 88, 104
  if f < sits then
    local calm = 1 - f / sits * 0.5
    pen.within({ x = math.sin(f * 0.26) * 13 * calm, isFlipped = math.cos(f * 0.26) < 0 }, function()
      body(pen, around, {
        isTurned = true,
        eyes = "dizzy",
        legs = stride(f),
        arms = { -3 + flicker(f, 3) * 5, 2 - flicker(f, 3) * 5 },
        y = flicker(f, 3),
      })
    end)
    return drawOrbit(pen, f)
  end
  if f < shakes then
    body(pen, around, { isSitting = true, eyes = "dizzy", arms = { 3, 3 }, y = if f == sits then 2 else flicker(f, 9) })
    return drawOrbit(pen, f * 0.7)
  end
  if f < over then
    -- Shakes its head, side to side.
    return pen.within({ isFlipped = flicker(f, 2) == 1 }, function()
      body(pen, around, { isTurned = true, eyes = "shut" })
    end)
  end
  body(pen, around, { eyes = "open" })
end)

-- What it does on its own, by time of day. The names are also what the panel offers.
function Acts.routineAt(hour)
  local outside = if hour == "day" then "sun" else "stars"
  return { "code", "wave", outside, "paint", "coffee", "fish", "butterfly", "stretch" }
end

-- What it does when it gets poked.
function Acts.tricksAt(hour)
  local outside = if hour == "day" then "sun" else "stars"
  return { "leap", "wave", "love", "code", "paint", outside, "coffee", "cheer" }
end

return Acts
