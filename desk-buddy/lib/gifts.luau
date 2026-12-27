--!nonstrict
-- What it does with a new version of itself: one comes down in a parachute, it shuts itself up in the
-- box to put it on, and out of it comes the new one.
--
-- `gift` and `reveal` are acts (see acts.luau). `unwrap` is a mood (see moods.luau): it lasts as long as
-- the download does. All of them have a tag of their own over their head, `top` units up and from frame
-- `tagFrom` on. What it says is told from outside. They read one more thing from `around`:
--   progress   0..1   how much of the new version is here; nil while nobody knows

local Acts = require("./acts.luau")
local Art = require("./art.luau")
local Moves = require("./moves.luau")

local body, flicker, isIn, scatter = Acts.body, Acts.flicker, Acts.isIn, Acts.scatter
local smooth, mix = Moves.smooth, Moves.mix

local Gifts = {}

-- ── A present from above ─────────────────────────────────────────────────────

-- It comes down beside it, in this many frames, from this high.
local FALL, FROM = 40, -58
local GIFT_X, GIFT_Y = 42, 8
local GIFT_FRAMES = 108

local function drawGift(pen, x, y)
  -- The bow, the lid and the box, with its ribbon.
  pen.art(Art.BOW, x + 3, y - 3, 1)
  pen.box(x - 1, y + 2, 18, 4, "b")
  pen.box(x - 1, y + 2, 18, 1, "s")
  pen.box(x, y + 6, 16, 10, "b")
  pen.box(x + 6, y + 2, 4, 14, "y")
  pen.box(x + 9, y + 3, 1, 13, "f")
end

local function drawChute(pen, x, y, fade)
  pen.within({ fade = fade }, function()
    pen.art(Art.CANOPY, x - 8, y - 28, 2)
    pen.line(x - 7, y - 16, x + 2, y - 1, "d")
    pen.line(x + 22, y - 16, x + 13, y - 1, "d")
  end)
end

Gifts.gift = {
  -- How high it hops when it sees what it is.
  lift = 5,
  frames = GIFT_FRAMES,
  room = 34,
  top = -14,
  tagFrom = FALL,
  draw = function(pen, f, around)
    local since = f - FALL
    local leaving = f - (GIFT_FRAMES - 10)
    if since < 0 then
      local t = f / FALL
      local x, y = GIFT_X + math.sin(f * 0.24) * 5 * (1 - t), mix(FROM, GIFT_Y, t)
      drawChute(pen, x, y, 1)
      drawGift(pen, x, y)
      return body(pen, around, {
        isTurned = true,
        arms = { 0, if t > 0.6 then -3 else 0 },
        look = { 1, if t < 0.75 then -1 else 0 },
        eyes = if isIn(f, 8, 16) or t > 0.85 then "wide" else "open",
      })
    end
    if since < 8 then
      -- What was holding it up comes down on the other side.
      drawChute(pen, GIFT_X + since * 2, GIFT_Y + since * 2, 1 - since / 8)
      for side = -1, 1, 2 do
        pen.box(GIFT_X + 7 + side * (9 + since * 1.5), 21 - since // 3, 2, 2, "c")
      end
    end
    -- Something moves in there, now and then.
    local isRestless = since % 22 < 6 and since > 10
    local jump = if isRestless then flicker(since, 2) * 2 else 0
    pen.within({ fade = if leaving > 0 then 1 - leaving / 10 else 1 }, function()
      drawGift(pen, GIFT_X, GIFT_Y - jump)
      for i = 0, 2 do
        if (since + i * 9) % 27 < 5 and since > 6 then
          pen.art(Art.STAR, GIFT_X - 4 + i * 10, -6 - i % 2 * 5, 1)
        end
      end
    end)
    local isGlad = since > 5 and leaving < 0
    local hop = if isGlad and since < 34 then math.max(0, math.sin(since * 0.7)) * 5 else 0
    pen.within({ y = -math.round(hop) }, function()
      body(pen, around, {
        isTurned = true,
        y = if hop == 0 then flicker(f, 5) else 0,
        arms = if isGlad and since < 34 then { -6, -8 } elseif isGlad then { 0, -2 - flicker(f, 4) * 3 } else { 0, 0 },
        look = { 1, 0 },
        eyes = if since < 6 then "wide" elseif isGlad and since % 40 < 30 then "happy" else "open",
        isBlushing = isGlad,
      })
    end)
  end,
}

-- ── Inside the box ───────────────────────────────────────────────────────────

-- The box that it fits in, in units: it goes up around it in this many frames, and then falls the lid.
local BOX_X, BOX_W, BOX_H = 2, 32, 17
local WALLS, LID = 6, 12
-- It gives a thump every so often, in frames.
local THUMP = 14
local BAR_W = 22

local function drawWalls(pen, high)
  local top = 24 - high
  pen.box(BOX_X, top, BOX_W, high, "b")
  pen.box(BOX_X, top, 1, high, "s")
  pen.box(16, top, 5, high, "y")
  pen.box(20, top, 1, high, "f")
end

local function drawLid(pen, x, y)
  pen.art(Art.BOW, x + 13, y - 5, 1)
  pen.box(x, y, 36, 5, "b")
  pen.box(x, y, 36, 1, "s")
  pen.box(x + 16, y, 5, 5, "y")
  pen.box(x + 20, y + 1, 1, 4, "f")
end

-- How much there is left, on the front of the box. Without knowing, a light goes from side to side.
local function drawBar(pen, f, progress)
  pen.box(6, 14, BAR_W + 3, 6, "k")
  pen.box(7, 15, BAR_W + 1, 4, "c")
  if progress then
    local full = math.floor(math.clamp(progress, 0, 1) * (BAR_W + 1) + 0.5)
    if full > 0 then
      pen.box(7, 15, full, 4, "v")
    end
  else
    local swing = 1 - math.abs(f % 24 / 12 - 1)
    pen.box(7 + math.round(swing * (BAR_W - 6)), 15, 7, 4, "v")
  end
end

-- What it does in there comes out through the gap.
local function drawBits(pen, f)
  for i = 0, 5 do
    local age = (f + i * 5) % 30
    local turn = (f + i * 5) // 30
    if age < 16 then
      local side = if i % 2 == 0 then -1 else 1
      local x = 17 + side * (12 + age * (1 + scatter(i + turn * 7)))
      local y = 4 - age * 2.2 + age * age * 0.13
      if i % 3 == 0 then
        pen.art(Art.GEAR, x, y, 1)
      elseif i % 3 == 1 then
        pen.art(Art.STAR, x, y, 1)
      else
        pen.box(x, y, 2, 2, "w")
      end
    end
  end
end

Gifts.unwrap = {
  frames = math.huge,
  room = 6,
  top = -20,
  tagFrom = LID,
  draw = function(pen, f, around)
    if f < LID then
      body(pen, around, {
        look = { 0, if f < WALLS then 1 else -1 },
        eyes = if f < WALLS then "open" else "wide",
        arms = if f < WALLS then { -3, -3 } else { 0, 0 },
      })
      drawWalls(pen, math.min(BOX_H, (f + 1) * 3))
      if f >= WALLS then
        drawLid(pen, 0, mix(-62, 2, smooth((f - WALLS) / (LID - WALLS))))
      end
      return
    end
    local since = f - LID
    local lap = since % THUMP
    local isLow, isUp = lap < 2, isIn(lap, 2, 6)
    local hop = if isUp then 2 else 0
    drawBits(pen, since)
    pen.within({ y = -hop, x = if isUp then flicker(since // THUMP, 1) * 2 - 1 else 0 }, function()
      -- Its eyes, in the dark, through the gap that the lid leaves.
      local look = if since % 56 < 20 then -2 elseif since % 56 < 40 then 2 else 0
      pen.box(4, 2, 28, 8, "k")
      pen.box(6, 4, 24, 6, "o")
      if since % 31 > 1 then
        pen.box(11 + look, 4, 3, 3, "k")
        pen.box(22 + look, 4, 3, 3, "k")
      end
      drawWalls(pen, BOX_H)
      drawBar(pen, since, around.progress)
      drawLid(pen, 0, if isLow then 2 elseif isUp then -4 else -2)
    end)
    if isLow then
      for side = -1, 1, 2 do
        pen.box(17 + side * (19 + lap * 2), 22 - lap, 2, 2, "c")
      end
    end
  end,
}

-- ── And out it comes ─────────────────────────────────────────────────────────

-- It shakes, more and more, until it bursts open.
local BURST, REVEAL_FRAMES = 18, 88
local CONFETTI = { "r", "y", "v", "s", "p", "f" }

local function drawBurst(pen, age)
  for i = 0, 27 do
    local speed = 2 + scatter(i) * 3.4
    local x = 17 + (scatter(i + 40) - 0.5) * speed * age * 0.62
    local y = 4 - speed * age + 0.13 * age * age
    if y < 23 and y > -62 and x > -40 and x < 74 then
      pen.box(x, y, 2, if flicker(age + i, 3) == 1 then 1 else 2, CONFETTI[i % #CONFETTI + 1])
    end
  end
end

Gifts.reveal = {
  frames = REVEAL_FRAMES,
  room = 14,
  top = -20,
  tagFrom = BURST,
  draw = function(pen, f, around)
    if f < BURST then
      local shake = if f % 2 == 0 then -1 else 1
      return pen.within({ x = shake * math.floor(f / 6) }, function()
        drawWalls(pen, BOX_H)
        drawLid(pen, 0, if f > 8 then 2 - flicker(f, 2) * 2 else 2)
      end)
    end
    local age = f - BURST
    if age < 9 then
      drawLid(pen, age * 2, 2 - age * 8)
    end
    local glad = { arms = { -8, -8 }, eyes = "happy", isBlushing = true }
    if age < 24 then
      Acts.drawLeap(pen, age % 12, around, glad)
    elseif f < REVEAL_FRAMES - 6 then
      glad.y = flicker(f, 3)
      body(pen, around, glad)
    else
      body(pen, around, {})
    end
    -- The sides of the box fall open on the ground.
    local high = BOX_H - age * 4
    if high > 0 then
      drawWalls(pen, high)
    elseif age < 40 then
      local fade = math.min(1, (40 - age) / 12)
      pen.within({ fade = fade }, function()
        pen.box(-10, 22, 14, 2, "b")
        pen.box(32, 22, 14, 2, "b")
      end)
    end
    drawBurst(pen, age)
  end,
}
Gifts.reveal.lift = Acts.cheer.lift

return Gifts
