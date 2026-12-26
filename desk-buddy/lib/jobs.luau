--!nonstrict
-- What it busies itself with while your coding agent works: the words Claude Code shows next to its
-- spinner, taken literally. "Cooking..." and there it is with a hat and a pan.
--
-- A job is an act (see acts.luau) that can go round and round, plus
--   verbs   the words it stands for, shown on a tag over its head
--   past    the word for having done it
--   top     how high the tag hangs, in units above its head

local Acts = require("./acts.luau")
local Art = require("./art.luau")
local Wardrobe = require("./wardrobe.luau")

local body, flicker, isIn, scatter = Acts.body, Acts.flicker, Acts.isIn, Acts.scatter

local Jobs = {}

local HATS = {
  chef = { "..www.www..", ".wwwwwwwww.", "wwwwwwwwwww", ".wwwwwwwww.", "..wwwwwww..", "..dwdwdwd..", "..wwwwwww.." },
  wizard = { "......bb...", ".....bbb...", "....bybb...", "....bbbb...", "...bbbbbb..", "...bbbybb..", "..bbbbbbb..", "bbbbbbbbbbb" },
}

local function job(frames, top, past, verbs, draw)
  return { frames = frames, room = 26, top = top, past = past, verbs = verbs, draw = draw }
end

local function drawBlink(f)
  return if f % 47 < 2 then "shut" else "open"
end

-- ── Cooking ──────────────────────────────────────────────────────────────────

-- The egg goes up, turns over and comes back, once every TOSS frames.
local TOSS, FLIGHT = 28, 14

local function drawEgg(pen, x, y, turn)
  if turn % 4 == 1 or turn % 4 == 3 then
    pen.box(x + 3, y - 3, 2, 8, "w")
    return pen.box(if turn % 4 == 1 then x + 5 else x + 1, y - 1, 2, 4, "y")
  end
  pen.box(x, y, 9, 2, "w")
  pen.box(x + 3, if turn % 4 == 0 then y - 1 else y + 2, 4, 1, "y")
end

Jobs.cook = job(TOSS * 4, -32, "COOKED", { "COOKING", "SAUTEING", "FLAMBEING", "SIMMERING", "SEASONING" }, function(pen, f, around)
  local lap = f % TOSS
  local isBlazing = f // TOSS % 4 == 3
  local isUp = isIn(lap, 6, 6 + FLIGHT)
  local dip = if isIn(lap, 3, 6) then 2 elseif isIn(lap, 6, 9) then -4 else 0
  local isGlad = isIn(lap, 6 + FLIGHT, TOSS)
  -- The stove, with its knobs, and the fire.
  pen.box(38, 17, 20, 7, "h")
  pen.box(37, 16, 22, 2, "g")
  pen.box(42, 20, 2, 2, "y")
  pen.box(47, 20, 2, 2, "y")
  pen.box(52, 20, 2, 2, "r")
  if isBlazing and isUp then
    pen.art(Art.FIRE[f % 3 + 1], 40, -1, 3)
  end
  pen.art(Art.FIRE[f // 2 % 3 + 1], 43, 11, 2)
  -- The pan, held by its handle.
  pen.box(32, 11 + dip, 9, 2, "n")
  pen.box(40, 9 + dip, 17, 2, "h")
  pen.box(41, 11 + dip, 15, 2, "h")
  if isUp then
    local t = (lap - 6) / FLIGHT
    drawEgg(pen, 44, 8 - math.sin(t * math.pi) * 30, (lap - 6) // 2)
  else
    drawEgg(pen, 44, 7 + dip, 0)
    for i = 0, 1 do
      pen.box(45 + i * 5, 3 - (f + i * 5) % 9, 1, 2, "w")
    end
  end
  body(pen, around, {
    isTurned = true,
    y = if dip > 0 then 1 else 0,
    arms = { 1, dip },
    look = { 0, if isUp then -1 else 1 },
    eyes = if isBlazing and isUp then "wide" elseif isGlad then "happy" else drawBlink(f),
    isBlushing = isGlad,
    hasHat = true,
  })
  pen.art(HATS.chef, 8, -13 + (if dip > 0 then 1 else 0), 2)
end)

-- ── Brewing ──────────────────────────────────────────────────────────────────

local CAULDRON = { "gggggggggg", ".hhhhhhhh.", "hghhhhhhhh", "hghhhhhhhh", "hhhhhhhhhh", ".hhhhhhhh." }
local POTIONS = { "v", "s", "p", "y" }

Jobs.brew = job(144, -16, "BREWED", { "BREWING", "CONCOCTING", "INFUSING", "FERMENTING", "PERCOLATING" }, function(pen, f, around)
  -- A new ingredient, a new colour.
  local lap = f % 36
  local potion = POTIONS[f // 36 % #POTIONS + 1]
  local isDropping = lap < 8
  local stir = math.sin(f * 0.45)
  if isDropping then
    pen.art(Art.STAR, 45, -12 + lap * 2.5, 1)
  end
  local spoon = 47 + stir * 5
  pen.line(33, 5, math.round(spoon), 8, "n")
  pen.art(CAULDRON, 38, 9, 2)
  pen.box(40, 8, 16, 2, potion)
  pen.box(40, 21, 2, 3, "h")
  pen.box(54, 21, 2, 3, "h")
  pen.art(Art.FIRE[f // 2 % 3 + 1], 43, 20, 1)
  pen.art(Art.FIRE[(f // 2 + 1) % 3 + 1], 48, 20, 1)
  for i = 0, 3 do
    local age = (f + i * 7) % 22
    local size = if age < 5 then 1 elseif age < 13 then 2 else 3
    if age < 18 then
      pen.box(41 + scatter(i + f // 22) * 13 + math.sin(age * 0.6 + i) * 1.5, 6 - age * 1.1, size, size, potion)
    end
  end
  if isIn(lap, 8, 13) then
    -- It takes it with a puff.
    for side = -1, 1, 2 do
      pen.box(47 + side * (lap - 5) * 2, 3 - (lap - 8) * 2, 3, 3, "w")
    end
  end
  body(pen, around, {
    isTurned = true,
    y = flicker(f, 7),
    arms = { -1, -6 + math.round(stir * 1.5) },
    look = { 0, 1 },
    eyes = if isIn(lap, 8, 13) then "wide" elseif isIn(lap, 13, 24) then "happy" else drawBlink(f),
  })
end)

-- ── Forging ──────────────────────────────────────────────────────────────────

local ANVIL = { "gggggggggg", "ghhhhhhhh.", "..hhhhh...", "...hhh....", "..hhhhhh.." }

Jobs.forge = job(120, -24, "FORGED", { "FORGING", "CRAFTING", "TEMPERING", "TINKERING", "HASHING" }, function(pen, f, around)
  local lap = f % 12
  local isRaised = lap < 7
  local isHit = lap == 8 or lap == 9
  -- The iron cools down between fires.
  local heat = f % 60
  pen.art(ANVIL, 38, 14, 2)
  pen.box(42, 12, 9, 2, if heat < 24 then "y" elseif heat < 44 then "f" else "r")
  if isRaised then
    pen.line(33, 2, 37, -8, "n")
    pen.box(33, -14, 11, 6, "h")
    pen.box(33, -14, 11, 2, "g")
  else
    pen.line(32, 9, 42, 7, "n")
    pen.box(42, 3, 6, 9, "h")
    pen.box(46, 3, 2, 9, "g")
  end
  if lap >= 8 then
    local age = lap - 7
    for i = 0, 7 do
      local vx, vy = (scatter(i + f // 12 * 8) - 0.5) * 9, 2 + scatter(i + 50) * 4
      pen.box(46 + vx * age, 11 - vy * age + 0.7 * age * age, 1, 1, if i % 2 == 0 then "y" else "f")
    end
  end
  body(pen, around, {
    isTurned = true,
    y = if isHit then 2 else 0,
    arms = if isRaised then { -3, -9 } else { 2, -1 },
    look = { 0, 1 },
    eyes = if isHit then "shut" else "fierce",
  })
end)

-- ── Conjuring ────────────────────────────────────────────────────────────────

local TREATS = { { Art.HEART, 2 }, { Art.BUG, 2 }, { Art.MUG, 2 }, { Art.NOTES[2], 2 }, { Art.CLOUD, 1.5 }, { Art.STAR, 3 } }

Jobs.conjure = job(#TREATS * 40, -34, "CONJURED", { "ENCHANTING", "MANIFESTING", "TRANSMUTING", "CONJURING", "PRESTIDIGITATING" }, function(pen, f, around)
  local lap = f % 40
  local treat = TREATS[f // 40 % #TREATS + 1]
  local isCasting = lap < 14
  local wave = if isCasting then math.sin(lap * 0.9) * 4 else 0
  local tipX, tipY = 45, -2 + wave
  if isCasting then
    -- Sparks gather in a spiral around the spot.
    for i = 0, 5 do
      local turn, reach = lap * 0.5 + i * math.pi / 3, 16 - lap
      pen.box(50 + math.cos(turn) * reach, -10 + math.sin(turn) * reach * 0.7, 1, 1, if i % 2 == 0 then "y" else "s")
    end
  elseif lap < 18 then
    local age = lap - 13
    for i = 0, 7 do
      local turn = i * math.pi / 4
      pen.box(49 + math.cos(turn) * age * 3, -11 + math.sin(turn) * age * 3, 3, 3, if i % 2 == 0 then "w" else "z")
    end
  end
  if lap >= 16 then
    pen.within({ y = math.sin(f * 0.35) * 2, fade = math.min(1, (40 - lap) / 6) }, function()
      local rows, size = treat[1], treat[2]
      pen.art(rows, 50 - #rows[1] * size / 2, -11 - #rows * size / 2, size)
    end)
  end
  pen.line(34, 7, math.round(tipX), math.round(tipY), "n")
  pen.box(math.round(tipX), math.round(tipY) - 1, 2, 2, "w")
  body(pen, around, {
    isTurned = true,
    y = flicker(f, 8),
    arms = { -4, -5 + math.round(wave / 2) },
    look = { 0, -1 },
    eyes = if isCasting then "fierce" elseif lap < 30 then "happy" else drawBlink(f),
    hasHat = true,
  })
  pen.art(HATS.wizard, 7, -15 + flicker(f, 8), 2)
end)

-- ── Sprouting ────────────────────────────────────────────────────────────────

local BLOOM = { ".a.", "aba", ".a." }
local PETALS = { { "p", "y" }, { "s", "w" }, { "y", "f" } }

Jobs.sprout = job(168, -18, "SPROUTED", { "SPROUTING", "GERMINATING", "CULTIVATING", "PHOTOSYNTHESIZING", "POLLINATING" }, function(pen, f, around)
  local lap = f % 168
  local ink = PETALS[f // 168 % #PETALS + 1]
  local isWatering = isIn(lap, 8, 78)
  local isOpen = lap >= 96
  local grown = math.clamp((lap - 24) / 66, 0, 1)
  local tall = math.floor(grown * 13)
  -- The pot, the stem, two leaves and the flower.
  pen.box(45, 18, 11, 2, "q")
  pen.box(46, 20, 9, 4, "r")
  if tall > 0 then
    pen.box(50, 18 - tall, 1, tall, "v")
  end
  if tall > 4 then
    pen.box(51, 14, 3, 2, "v")
  end
  if tall > 7 then
    pen.box(47, 11, 3, 2, "v")
  end
  if isOpen then
    local size = if lap < 100 then 1 else 2
    pen.art(BLOOM, 50.5 - size * 1.5, 5.5 - size * 1.5, size, ink[1])
    pen.box(50.5 - size / 2, 5.5 - size / 2, size, size, ink[2])
  elseif tall > 9 then
    pen.box(49, 17 - tall, 3, 2, ink[1])
  end
  if isWatering then
    -- The can tips over the pot, and the water does the rest.
    pen.box(34, 1, 9, 7, "s")
    pen.box(36, -2, 5, 1, "b")
    pen.box(35, -1, 1, 2, "b")
    pen.box(41, -1, 1, 2, "b")
    pen.line(43, 5, 47, 3, "s")
    for i = 0, 2 do
      pen.box(47 + i * 2, 5 + (f * 2 + i * 4) % 11, 1, 2, "s")
    end
  end
  body(pen, around, {
    isTurned = true,
    y = if isOpen then flicker(f, 3) else flicker(f, 9),
    arms = if isWatering then { -1, -5 } elseif isIn(lap, 96, 140) then { -8, -8 } else { 1, 1 },
    look = { 0, if isOpen then 0 else 1 },
    eyes = if isIn(lap, 96, 150) then "happy" else drawBlink(f),
    isBlushing = isIn(lap, 96, 150),
  })
end)

-- ── Hatching ─────────────────────────────────────────────────────────────────

local EGG = { "..cc..", ".cccc.", "cccccc", "cccccd", "cccccd", ".cddd." }
local SHELL = { "c.c.cc", "cccccd", ".cddd." }
local CHICK = { ".yy..", "ykyff", "yyyy.", "yyyy.", ".f.f." }

Jobs.hatch = job(160, -16, "HATCHED", { "HATCHING", "INCUBATING", "NESTING", "ROOSTING" }, function(pen, f, around)
  local lap = f % 160
  local cracks, out, goes = 76, 96, 130
  local shake = if isIn(lap, 40, out) and lap % 14 < 5 then flicker(f, 1) * 2 - 1 else 0
  -- A nest.
  pen.box(39, 21, 20, 3, "n")
  pen.box(37, 19, 3, 3, "n")
  pen.box(58, 19, 3, 3, "n")
  if lap < out then
    pen.art(EGG, 43 + shake, 9, 2)
    if lap > cracks then
      pen.line(45 + shake, 15, 48 + shake, 17, "h")
      pen.line(49 + shake, 17, 53 + shake, 15, "h")
    end
  else
    local t = lap - goes
    local hop = if lap < goes then flicker(f, 3) * 2 else math.abs(math.sin(t * 0.6)) * 6
    pen.art(SHELL, 43, 15, 2)
    -- Off it goes, into the world.
    pen.within({ x = math.max(0, t) * 0.6, fade = math.min(1, (158 - lap) / 6) }, function()
      pen.art(CHICK, 44, 7 - hop, 2)
    end)
  end
  local isMoved = lap >= out
  body(pen, around, {
    isTurned = true,
    isSitting = lap < cracks,
    y = if isMoved then flicker(f, 3) else flicker(f, 12),
    arms = if isMoved then { -7, -7 } else { 1, 1 },
    look = { 0, if lap < out then 1 else 0 },
    eyes = if isIn(lap, cracks, out) then "wide" elseif isMoved then "happy" else drawBlink(f),
    isBlushing = isMoved,
  })
end)

-- ── Levitating ───────────────────────────────────────────────────────────────

Jobs.levitate = job(120, -28, "LEVITATED", { "LEVITATING", "PHILOSOPHISING", "VIBING", "CHANNELING", "ORBITING" }, function(pen, f, around)
  local rise = math.min(1, f / 14)
  local lift = rise * (12 + math.sin(f * 0.16) * 3)
  local function orbit(isBehind)
    for i = 0, 4 do
      local turn = f * 0.13 + i * math.pi * 2 / 5
      if (math.sin(turn) < 0) == isBehind then
        local x, y = 17 + math.cos(turn) * 27 * rise, 12 - lift + math.sin(turn) * 7
        pen.box(x, y, 3, 3, if i % 2 == 0 then "s" else "y")
        pen.box(x, y + 2, 3, 1, if i % 2 == 0 then "b" else "f")
      end
    end
  end
  orbit(true)
  -- Its shadow stays on the ground.
  local wide = 22 - lift * 0.6
  pen.box(18 - wide / 2, 23, wide, 1, "h")
  pen.within({ y = -lift }, function()
    body(pen, around, { isSitting = true, arms = { 2, 2 }, eyes = if f < 6 then "open" else "shut" })
    -- A third eye would be too much. A halo will do.
    if rise == 1 then
      local halo = flicker(f, 8) - 5 - Wardrobe.heightOf(around.wears and around.wears.hat)
      pen.box(12, halo, 12, 1, "y")
      pen.box(10, halo + 1, 2, 1, "y")
      pen.box(24, halo + 1, 2, 1, "y")
    end
  end)
  orbit(false)
end)
-- Up to the halo.
Jobs.levitate.lift = 20

-- ── Jamming ──────────────────────────────────────────────────────────────────

local GUITAR = {
  "..............kk.",
  ".............knk.",
  "............nnk..",
  "...........nn....",
  "..yy......nn.....",
  ".yyyyyyy.nn......",
  "yyyyyyyynny......",
  "yyyyykknnyy......",
  "yfyyykkkyyy......",
  ".ffyyykkyy.......",
  "...fffyy.........",
}

Jobs.jam = job(144, -30, "COMPOSED", { "NOODLING", "IMPROVISING", "HARMONIZING", "COMPOSING", "GROOVING" }, function(pen, f, around)
  local isSolo = f % 144 >= 96
  local strum = flicker(f, if isSolo then 1 else 3)
  -- Up and down the neck.
  local fret = if isSolo then math.sin(f * 0.8) * 3 else flicker(f, 12) * 2
  local sway = if isSolo then 0 else flicker(f, 6) * 2 - 1
  for i = 0, 2 do
    local age = (f + i * 9) % 27
    pen.within({ x = math.sin(age * 0.35 + i) * 3, y = -age * 1.1, fade = if age < 18 then 1 else (27 - age) / 9 }, function()
      pen.float(Art.NOTES[(f + i * 9) // 27 % 2 + 1], 38 + i * 7, -2, if isSolo then 2 else 1.5)
    end)
  end
  pen.within({ x = sway }, function()
    body(pen, around, {
      y = if isSolo then 2 + flicker(f, 3) else flicker(f, 6),
      arms = { 3, -2 + math.round(fret) },
      legs = if isSolo and flicker(f, 6) == 1 then { 0, 0, 0, 4 } else { 0, 0, 0, 0 },
      eyes = if isSolo then "shut" else "happy",
      isBlushing = isSolo,
    })
    pen.art(GUITAR, 3, 2, 2)
    -- The strings, and the paw that plays them.
    pen.line(14, 17, 29, 4, "c")
    pen.box(9 + strum, 12 + strum * 4, 6, 5, "o")
  end)
end)

-- ── Shifts ───────────────────────────────────────────────────────────────────

-- The names, in the order the panel lists them.
Jobs.NAMES = { "cook", "brew", "jam", "forge", "conjure", "sprout", "hatch", "levitate" }

-- How long it stays at each job, how many it does in a row, and how long it goes about its own
-- business before the next ones, in milliseconds.
local STINT, STINTS, BREAK = 24000, 4, 30000

-- Goes through all the jobs in some order, with a break now and then. `memory` is what another
-- shift left behind, to carry on from there.
function Jobs.newShift(memory)
  local shift = {}
  local deck = {}
  local name, untilWhen, done = nil, -math.huge, 0
  if memory then
    name, untilWhen, done = memory.name, memory.untilWhen, memory.done
  end

  local function deal()
    if #deck == 0 then
      deck = table.clone(Jobs.NAMES)
      -- The bubble with the dots: some work is just thinking.
      table.insert(deck, "think")
      for i = #deck, 2, -1 do
        local j = math.random(i)
        deck[i], deck[j] = deck[j], deck[i]
      end
    end
    return table.remove(deck)
  end

  -- The job for this moment, or nil on its break.
  function shift.at(now)
    if now < untilWhen then
      return name
    end
    if done >= STINTS then
      name, done, untilWhen = nil, 0, now + BREAK
    else
      name, done, untilWhen = deal(), done + 1, now + STINT
    end
    return name
  end

  -- Nothing before the first job.
  function shift.memory()
    return if untilWhen > 0 then { name = name, untilWhen = untilWhen, done = done } else nil
  end

  return shift
end

return Jobs
