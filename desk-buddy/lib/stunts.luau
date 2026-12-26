--!nonstrict
-- The showy ways of getting around: a cape, an umbrella, a skateboard, a bug hunt, a meteor and a
-- walk up the walls. See ways.luau for what a way and a world are.

local Acts = require("./acts.luau")
local Art = require("./art.luau")
local Moves = require("./moves.luau")

local body, flicker, isIn, stride, scatter = Acts.body, Acts.flicker, Acts.isIn, Acts.stride, Acts.scatter
local smooth, mix, width, height, inside = Moves.smooth, Moves.mix, Moves.width, Moves.height, Moves.inside
local landing, drawHanging = Moves.landing, Moves.drawHanging

local Stunts = {}

local GALLOP = { { 4, 0, 4, 0 }, { 0, 4, 0, 4 } }

local function heading(from, to)
  return if to >= from then 1 else -1
end

-- ── On the spot: a backflip ──────────────────────────────────────────────────

-- One turn, or two when it feels like showing off.
function Stunts.flip(x, world)
  local way = if math.random() < 0.5 then 1 else -1
  local turns = if math.random() < 0.3 then 2 else 1
  local crouch, air = 0.28, 0.5 + turns * 0.2
  local high = math.min(world.ground * 0.5, (18 + turns * 14) * world.unit)
  local age = 0
  return {
    name = "flipping",
    step = function(dt)
      age += dt
      local t = (age - crouch) / air
      if t >= 1 then
        return nil
      elseif t < 0 then
        return { x = x, y = world.ground, turn = 0 }
      end
      return { x = x, y = world.ground - 4 * high * t * (1 - t), turn = -way * 360 * turns * smooth(t) }
    end,
    draw = function(pen, _f, around)
      local isReady = age < crouch
      pen.within({ isFlipped = way < 0 }, function()
        body(pen, around, {
          isTurned = true,
          y = if isReady then 5 else 0,
          arms = if isReady then { 4, 4 } else { -4, -7 },
          legs = if isReady then nil else { 3, 3, 3, 3 },
          eyes = if isReady then "fierce" else "happy",
        })
      end)
    end,
    land = landing(),
  }
end

-- ── Up, up and away: a cape and a loop ───────────────────────────────────────

local CAPES = {
  { "......rrr", "...rrrrrr", ".rrrrrrrr", "rrrrrrrrr", ".qqrrrrrr", "...qqqrrr" },
  { ".......rr", "rr..rrrrr", "rrrrrrrrr", ".qrrrrrrr", "..qqqrrrr", ".....qqrr" },
}

function Stunts.cape(fromX, toX, world)
  local way = heading(fromX, toX)
  local crouch, climb, loop, dive = 0.45, 0.95, 0.85, 1.0
  local rise = math.min(world.ground - height(world) * 2.6, 430)
  local radius = math.min(rise * 0.3, 42 * world.unit)
  local hasLoop = rise > height(world) * 3
  local midX, topY = (fromX + toX) / 2, world.ground - rise
  local age = 0
  local way_ = { name = "soaring" }

  -- Where it is `t` seconds after taking off, and how steep it flies.
  local function at(t)
    if t < climb then
      local p = t / climb
      local slope = math.atan2(-math.cos(p * math.pi / 2) * rise * math.pi / 2, math.max(1, math.abs(midX - fromX)))
      return mix(fromX, midX, p), world.ground - rise * math.sin(p * math.pi / 2), math.deg(slope)
    end
    t -= climb
    if hasLoop then
      if t < loop then
        local a = t / loop * math.pi * 2
        return midX + way * math.sin(a) * radius, topY - (1 - math.cos(a)) * radius, -math.deg(a)
      end
      t -= loop
    end
    local p = t / dive
    if p >= 1 then
      return nil
    end
    local slope = math.atan2(math.sin(p * math.pi / 2) * rise * math.pi / 2, math.max(1, math.abs(toX - midX)))
    return mix(midX, toX, p), world.ground - rise * math.cos(p * math.pi / 2), math.deg(slope)
  end

  function way_.step(dt)
    age += dt
    if age < crouch then
      return { x = fromX, y = world.ground, turn = 0 }
    end
    local x, y, slope = at(age - crouch)
    if x == nil then
      return nil
    end
    return { x = x, y = y, turn = slope * way }
  end

  function way_.draw(pen, f, around)
    pen.within({ isFlipped = way < 0 }, function()
      local isReady = age < crouch
      pen.art(CAPES[f // 2 % 2 + 1], if isReady then -8 else -12, if isReady then 6 else 3, 2)
      if not isReady then
        -- The wind it leaves behind.
        for i, at in { 1, 10, 19 } do
          pen.box(-22 - (f * 6 + i * 5) % 14, at, 6, 1, "w")
        end
        pen.box(33, 7, 8, 6, "o")
      end
      body(pen, around, {
        isTurned = true,
        y = if isReady then 5 else 0,
        arms = if isReady then { 2, 2 } else { 0, -4 },
        legs = if isReady then nil else { 5, 4, 5, 4 },
        eyes = "fierce",
      })
      pen.box(16, 11, 7, 5, "y")
      pen.box(18, 12, 3, 3, "r")
    end)
  end

  -- One fist on the ground, then the pose.
  way_.land = {
    frames = 34,
    room = 2,
    draw = function(pen, f, around)
      pen.within({ isFlipped = way < 0 }, function()
        local isLow = f < 11
        pen.within({ fade = if f < 28 then 1 else (34 - f) / 7 }, function()
          pen.art(CAPES[f // 5 % 2 + 1], -8, if isLow then 9 else 5, 2)
        end)
        if f < 8 then
          for side = -1, 1, 2 do
            pen.box(18 + side * (16 + f * 3), 21 - f % 3, 3, 2, "z")
            pen.box(18 + side * (12 + f * 4), 17 - f, 2, 2, "w")
          end
        end
        body(pen, around, {
          isTurned = true,
          y = if isLow then 7 else 0,
          arms = if isLow then { -6, 1 } else { 2, -1 },
          eyes = if f < 16 then "fierce" else "happy",
        })
        if f < 28 then
          pen.box(16, if isLow then 18 else 11, 7, 5, "y")
          pen.box(18, if isLow then 19 else 12, 3, 3, "r")
        end
        if isIn(f, 14, 20) then
          pen.art(Art.STAR, 33, 0, 1)
        end
      end)
    end,
  }
  return way_
end

-- ── With the wind: an umbrella ───────────────────────────────────────────────

local UMBRELLA = {
  ".......n.......",
  "....rrcccrr....",
  "..rrrccccrrcc..",
  ".crrrccccrrrcc.",
  "ccrrrccccrrrccc",
  "c..r..cc..r...c",
}

local function drawUmbrella(pen, size)
  pen.box(32, -18, 1, 20, "n")
  pen.art(UMBRELLA, 32.5 - 7.5 * size, -18 - 5 * size + 4, size)
end

local function foldUmbrella(pen, f)
  if f < 9 then
    pen.within({ fade = 1 - f / 10 }, function()
      drawUmbrella(pen, 3)
    end)
  end
end

local function drawGust(pen, f)
  for i, at in { -34, -12, 8, 18 } do
    local x = -40 + (f * 7 + i * 31) % 110
    pen.box(x, at, 9, 1, "w")
    pen.box(x + 7, at - 1, 3, 1, "w")
  end
end

-- A gust picks it up and sets it down somewhere else.
function Stunts.umbrella(fromX, toX, world)
  local rise = math.min(world.ground - height(world) * 2.4, 260 + math.random() * 200)
  local opens = 0.5
  local time = math.clamp(math.abs(toX - fromX) / 120, 4.5, 9)
  local age = 0
  return {
    name = "umbrella",
    step = function(dt)
      age += dt
      local t = (age - opens) / time
      if t < 0 then
        return { x = fromX, y = world.ground, turn = 0 }
      elseif t >= 1 then
        return nil
      end
      -- Up in a hurry, down with all the time in the world.
      local up = if t < 0.32 then smooth(t / 0.32) else 1 - (t - 0.32) / 0.68
      local sway = math.min(1, t * 6, (1 - t) * 6)
      return {
        x = mix(fromX, toX, smooth(t)) + math.sin(age * 1.8) * 16 * sway,
        y = world.ground - rise * up,
        turn = math.cos(age * 1.8) * 11 * sway,
      }
    end,
    draw = function(pen, f, around)
      local isOpening = age < opens
      drawUmbrella(pen, if isOpening then 1 + math.floor(age / opens * 3) else 3)
      if not isOpening and (age - opens) / time < 0.34 then
        drawGust(pen, f)
      end
      drawHanging(pen, f, around, {
        arms = { -2, -7 },
        eyes = if isOpening then "wide" else "happy",
        look = { 0, if isOpening then -1 else 1 },
      })
    end,
    land = landing(foldUmbrella),
  }
end

-- Comes down from outside with it.
function Stunts.umbrellaFromAbove(x, world)
  local goal = inside(x, world)
  local y, age = -height(world) * 1.6, 0
  return {
    name = "umbrella",
    step = function(dt)
      age += dt
      y += mix(150, 105, math.min(1, age)) * dt
      if y >= world.ground then
        return nil
      end
      local sway = math.min(1, (world.ground - y) / 160)
      return { x = goal + math.sin(age * 1.6) * 34 * sway, y = y, turn = math.cos(age * 1.6) * 12 * sway }
    end,
    draw = function(pen, f, around)
      drawUmbrella(pen, 3)
      drawHanging(pen, f, around, { arms = { -2, -7 }, eyes = if f % 60 < 40 then "happy" else "open", look = { 0, 1 } })
    end,
    land = landing(foldUmbrella),
  }
end

-- ── Out of the sky: a meteor ─────────────────────────────────────────────────

-- A round blot, in steps of two units.
local function drawBlot(pen, cx, cy, radius, ink)
  for dy = -radius, radius - 1, 2 do
    local half = math.floor(math.sqrt(math.max(0, radius * radius - (dy + 1) * (dy + 1))) / 2 + 0.5) * 2
    pen.box(cx - half, cy + dy, half * 2, 2, ink)
  end
end

local function drawFireball(pen, f, way)
  -- The tail points back to where it comes from, and licks to both sides.
  for i = 8, 1, -1 do
    local wobble = (scatter(i * 7 + f) - 0.5) * 8
    local ink = if i > 5 then "q" elseif i > 2 then "r" else "f"
    drawBlot(pen, 18 - way * i * 6 + wobble, 11 - i * 8, 18 - i * 2, ink)
  end
  drawBlot(pen, 18, 12, 26, "r")
  drawBlot(pen, 18, 13, 24, "f")
  drawBlot(pen, 18, 14, 20, "y")
end

-- The crater, and itself in it, a little toasted.
local function crash()
  return {
    frames = 66,
    room = 6,
    draw = function(pen, f, around)
      local isDown = f < 34
      if f < 12 then
        for i = 0, 11 do
          local vx, vy = (scatter(i) - 0.5) * 11, 2 + scatter(i + 20) * 5
          local y = 20 - vy * f + 0.45 * f * f
          if y < 24 then
            pen.box(18 + vx * f, y, 3, 3, if i % 3 == 0 then "f" elseif i % 3 == 1 then "h" else "n")
          end
        end
        for side = -1, 1, 2 do
          pen.box(18 + side * (14 + f * 3), 20 - f * 0.4, math.max(1, 6 - f / 2), 4, "g")
        end
      end
      if f < 52 then
        pen.box(-4, 22, 8, 2, "n")
        pen.box(32, 22, 8, 2, "n")
        pen.box(-1, 20, 4, 2, "n")
        pen.box(33, 20, 4, 2, "n")
      end
      -- Smoke, until it shakes it off.
      if isDown then
        for i = 0, 2 do
          local age = (f + i * 6) % 18
          pen.within({ fade = 1 - age / 20 }, function()
            pen.box(8 + i * 8 + math.sin(age * 0.5 + i) * 2, 4 - age * 1.4, 4, 4, "h")
          end)
        end
      end
      if isIn(f, 34, 46) then
        return pen.within({ isFlipped = flicker(f, 2) == 1 }, function()
          body(pen, around, { isTurned = true, eyes = "shut" })
        end)
      end
      body(pen, around, {
        isSitting = isDown,
        y = if f < 3 then 5 else flicker(f, 8),
        arms = if isDown then { 3, 3 } elseif f < 60 then { -8, -8 } else { 0, 0 },
        eyes = if f < 26 then "dizzy" elseif isDown then "shut" elseif f < 62 then "happy" else "open",
      })
      if f < 26 then
        Acts.drawOrbit(pen, f)
      end
    end,
  }
end

function Stunts.meteor(x, world)
  local goal = inside(x, world)
  local way = if goal > world.w / 2 then 1 else -1
  local fromY = -height(world) * 3
  local reach = math.min((world.ground - fromY) * 0.85, if way > 0 then goal + width(world) else world.w - goal)
  local waits, falls = 0.7, 0.75
  local age = 0
  return {
    name = "meteor",
    step = function(dt)
      age += dt
      local t = math.max(0, age - waits) / falls
      if t >= 1 then
        return nil
      end
      -- It gets there faster and faster.
      local done = t * (0.45 + 0.55 * t)
      return { x = mix(goal - way * reach, goal, done), y = mix(fromY, world.ground, done), turn = 0 }
    end,
    draw = function(pen, f, around)
      drawFireball(pen, f, way)
      Moves.drawHeld(pen, f, around, false)
    end,
    land = crash(),
  }
end

-- ── On wheels ────────────────────────────────────────────────────────────────

local function drawBoard(pen, x, y)
  pen.box(x, y - 1, 3, 1, "s")
  pen.box(x + 31, y - 1, 3, 1, "s")
  pen.box(x + 2, y, 30, 2, "s")
  pen.box(x + 6, y + 2, 4, 2, "w")
  pen.box(x + 24, y + 2, 4, 2, "w")
end

-- Rolls across and does its trick on the way: a jump, a whole turn, and down on all four wheels.
function Stunts.skate(fromX, toX, world)
  local way = heading(fromX, toX)
  local far = math.abs(toX - fromX)
  local speed = math.max(250, 105 * world.unit)
  local air = 0.75
  local jumpAt = math.max(0, far / 2 - speed * air / 2)
  local high = math.min(world.ground * 0.4, 34 * world.unit)
  local gone, sinceJump = 0, 0
  return {
    name = "skating",
    step = function(dt)
      local left = far - gone
      -- It starts with a push and brakes at the end.
      gone += speed * math.min(1, 0.35 + gone / 160, 0.3 + left / 160) * dt
      if gone >= far then
        return nil
      end
      local x, t = fromX + way * gone, 0
      if gone > jumpAt then
        sinceJump += dt
        t = sinceJump / air
      end
      if t <= 0 or t >= 1 then
        return { x = x, y = world.ground - 4 * world.unit, turn = 0 }
      end
      return {
        x = x,
        y = world.ground - 4 * world.unit - 4 * high * t * (1 - t),
        turn = if far > speed * 1.3 then way * -360 * smooth(t) else 0,
      }
    end,
    draw = function(pen, f, around)
      local isAir = sinceJump > 0 and sinceJump < air
      local isPushing = not isAir and gone < jumpAt and f % 14 < 5
      pen.within({ isFlipped = way < 0 }, function()
        drawBoard(pen, 1, 24)
        if not isAir then
          pen.box(-8 - (f % 3) * 3, 26, 4, 1, "z")
        end
        body(pen, around, {
          isTurned = true,
          y = if isAir then 4 else 1 + flicker(f, 5),
          arms = if isAir then { -8, -6 } elseif isPushing then { 2, -3 } else { -3, 0 },
          eyes = if isAir then "wide" else "happy",
          hasHat = true,
        })
        -- A cap, back to front.
        pen.box(9, -2 + (if isAir then 4 else 1 + flicker(f, 5)), 18, 3, "b")
        pen.box(3, 0 + (if isAir then 4 else 1 + flicker(f, 5)), 7, 2, "b")
      end)
    end,
    land = landing(function(pen, f)
      if f < 10 then
        pen.within({ isFlipped = way < 0, fade = 1 - math.max(0, f - 5) / 6 }, function()
          drawBoard(pen, 1 + f * 4, 20)
        end)
      end
    end),
  }
end

-- ── A bug hunt ───────────────────────────────────────────────────────────────

-- A bug chases it, until it remembers what it does for a living.
function Stunts.chase(fromX, toX, world)
  local way = heading(fromX, toX)
  local far = math.abs(toX - fromX)
  local speed = math.max(230, 78 * world.unit)
  local flees = far / speed
  local thinks, hunts = 0.9, math.min(flees * 0.55, 2.2)
  local caught = flees + thinks + hunts
  local age, x = 0, fromX
  return {
    name = "debugging",
    step = function(dt)
      age += dt
      if age < flees then
        x = fromX + way * speed * age
      elseif age >= flees + thinks and age < caught then
        x -= way * speed * 0.8 * dt
      elseif age >= caught then
        return nil
      end
      return { x = x, y = world.ground, turn = 0 }
    end,
    draw = function(pen, f, around)
      local isHunting = age >= flees + thinks
      local isFleeing = age < flees
      local side = if isHunting or not isFleeing then -way else way
      pen.within({ isFlipped = side < 0 }, function()
        local hop = math.abs(math.sin(f * 0.8)) * 5
        if isFleeing then
          pen.art(Art.BUG, -20 + math.sin(f * 0.3) * 3, 11 - hop, 2)
        elseif isHunting then
          -- Now it is the bug who runs, and there is a net.
          pen.art(Art.BUG, 52 - (age - flees - thinks) / hunts * 8, 11 - hop, 2)
          local swing = flicker(f, 3) * 4
          pen.line(34, 6, 44, -4 + swing, "n")
          pen.box(43, -8 + swing, 9, 1, "n")
          pen.box(44, -7 + swing, 7, 6, "w")
          pen.box(46, -5 + swing, 3, 2, "z")
        else
          pen.art(Art.BUG, 46, 12, 2)
          if age - flees > 0.3 then
            pen.art(Art.BANG, 16, -16, 2)
          end
        end
        body(pen, around, {
          isTurned = true,
          legs = if isFleeing or isHunting then GALLOP[f % 2 + 1] else nil,
          arms = if isFleeing then { -7, -5 } elseif isHunting then { -4, -5 } else { 0, 0 },
          y = if isFleeing or isHunting then flicker(f, 1) else 0,
          eyes = if isFleeing then "wide" elseif isHunting then "fierce" else "open",
        })
      end)
    end,
    -- Got it.
    land = {
      frames = 40,
      room = 14,
      draw = function(pen, f, around)
        if f < 30 then
          pen.art(Art.BUG, 13, -14 - flicker(f, 3) * 2, 2)
        end
        if f < 8 then
          for i = 0, 5 do
            local turn = i * math.pi / 3
            pen.box(18 + math.cos(turn) * (8 + f * 2), -8 + math.sin(turn) * (8 + f * 2), 2, 2, "y")
          end
        end
        body(pen, around, {
          arms = if f < 30 then { -8, -8 } else { 0, 0 },
          eyes = if f < 34 then "happy" else "open",
          y = flicker(f, 3),
          isBlushing = f < 34,
        })
      end,
    },
  }
end

-- ── Up the walls ─────────────────────────────────────────────────────────────

-- Walks to the nearest side, up the wall and along the ceiling, until it looks down. `fall` makes
-- the way that follows from a release (see Ways.toss).
function Stunts.climb(fromX, world, fall)
  local bw, bh, unit = width(world), height(world), world.unit
  local way = if fromX + bw / 2 > world.w / 2 then 1 else -1
  local pace = math.max(58 * unit, world.w / 11)
  local climbs = math.max(46 * unit, world.ground / 5.5)
  local floor = world.ground + bh
  local wallX = if way > 0 then world.w - 30 * unit else -6 * unit
  local cornerX = if way > 0 then world.w - bw else 0
  local stroll = math.min(world.w * 0.35, 260 + math.random() * 320)
  local corner, hangs = 0.32, 0.9
  -- { seconds, from x, from y, from turn, to x, to y, to turn }
  local low, high = floor - 30 * unit, 6 * unit
  local legs = {
    { math.abs(cornerX - fromX) / pace, fromX, world.ground, 0, cornerX, world.ground, 0 },
    { corner, cornerX, world.ground, 0, wallX, low, -90 * way },
    { math.max(0.1, (low - high) / climbs), wallX, low, -90 * way, wallX, high, -90 * way },
    { corner, wallX, high, -90 * way, cornerX, 0, -180 * way },
    { stroll / pace, cornerX, 0, -180 * way, cornerX - way * stroll, 0, -180 * way },
    { hangs, cornerX - way * stroll, 0, -180 * way, cornerX - way * stroll, 0, -180 * way },
  }
  local leg, age = 1, 0
  local self = { name = "climbing" }

  function self.step(dt)
    age += dt
    while age >= legs[leg][1] do
      age -= legs[leg][1]
      leg += 1
      if leg > #legs then
        self.next = fall({ x = cornerX - way * stroll, y = 0, vx = 0, vy = 40, turn = -180 * way }, world)
        return nil
      end
    end
    local now = legs[leg]
    local t = age / now[1]
    return { x = mix(now[2], now[5], t), y = mix(now[3], now[6], t), turn = mix(now[4], now[7], t) }
  end

  function self.draw(pen, f, around)
    local isStuck = leg == #legs
    pen.within({ isFlipped = way < 0 }, function()
      body(pen, around, {
        isTurned = true,
        legs = if isStuck then nil else stride(f),
        arms = if isStuck then { -6 + flicker(f, 2) * 4, -2 - flicker(f, 2) * 4 } else { flicker(f, 2), 1 - flicker(f, 2) },
        y = if isStuck then 0 else flicker(f, 2),
        eyes = if isStuck then "wide" elseif f % 41 < 2 then "shut" else "happy",
        look = if isStuck then { 0, -1 } else nil,
      })
    end)
  end
  return self
end

return Stunts
