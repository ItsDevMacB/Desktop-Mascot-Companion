--!nonstrict
-- What the ways of moving have in common (see ways.luau for what a way and a world are).

local Acts = require("./acts.luau")
local Pen = require("./pen.luau")

local body, flicker, stride = Acts.body, Acts.flicker, Acts.stride

local Moves = {}

Moves.GRAVITY = 1900

local function smooth(t)
  return t * t * (3 - 2 * t)
end

local function mix(a, b, t)
  return a + (b - a) * t
end

local function width(world)
  return Pen.BODY.w * world.unit
end

local function height(world)
  return Pen.BODY.h * world.unit
end

-- Keeps a landing spot inside the output.
local function inside(x, world)
  return math.clamp(x, 8, math.max(8, world.w - width(world) - 8))
end

-- ── Landings ─────────────────────────────────────────────────────────────────

-- Feet on the ground: it squashes, raises some dust and straightens up. `leave` paints whatever
-- it lets go of.
local function landing(leave)
  return {
    frames = 14,
    room = 0,
    draw = function(pen, f, around)
      if leave then
        leave(pen, f)
      end
      local isLow = f < 3
      body(pen, around, {
        y = if isLow then 4 else 0,
        arms = if isLow then { 4, 4 } else { 0, 0 },
        eyes = if isLow then "shut" elseif f < 11 then "happy" else "open",
      })
      if f <= 6 then
        pen.within({ fade = 1 - f / 8 }, function()
          for side = -1, 1, 2 do
            pen.box(17 + side * (15 + f * 2), 22 - f * 0.5, 2, 2, "z")
            pen.box(17 + side * (11 + f * 3), 21 - f, 1, 1, "w")
          end
        end)
      end
    end,
  }
end

-- ── In the hand and in the air ───────────────────────────────────────────────

-- Held, kicking. Spun too much, it is not having fun any more.
local function drawHeld(pen, f, around, isSick, isHurt)
  local isUp = flicker(f, 2) == 1
  body(pen, around, {
    eyes = if isHurt then "shut" elseif isSick then "dizzy" else "wide",
    arms = if isSick then { 3, 3 } elseif isUp then { -7, -3 } else { -3, -7 },
    legs = if isSick then { 0, 1, 0, 1 } else stride(f),
    look = if isSick then nil else around.look,
  })
  if isSick then
    Acts.drawOrbit(pen, f)
  end
end

local function drawHanging(pen, f, around, pose)
  pose.legs = if flicker(f, 5) == 1 then { 1, 0, 1, 0 } else { 0, 1, 0, 1 }
  body(pen, around, pose)
end

-- Off screen for a moment before coming back.
local function away(seconds, x, y, nextWay)
  local age = 0
  return {
    name = "away",
    next = nextWay,
    step = function(dt)
      age += dt
      return if age < seconds then { x = x, y = y, turn = 0 } else nil
    end,
    draw = function() end,
  }
end

Moves.smooth, Moves.mix = smooth, mix
Moves.width, Moves.height, Moves.inside = width, height, inside
Moves.landing, Moves.away = landing, away
Moves.drawHeld, Moves.drawHanging = drawHeld, drawHanging

return Moves
