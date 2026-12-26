--!nonstrict
-- Every way it can move across the screen: falling, flying, walking, coming back from outside.
--
-- Positions are logical pixels of the output, for the top-left corner of its body. A world is
--   { w, h, unit, ground }   output size, pixels per unit, and the y where it stands
--   hasWalls                 whether the edges of the screen are solid: it bounces, never leaves
--
-- A way is a table with
--   step(dt)             advances and returns { x, y, turn }, or nil once it is over
--   draw(pen, f, around) how it looks on the way
--   land                 the act that closes it, if any
--   next                 when over, the way that follows instead of landing
--   name                 what the panel says it is doing
--   isCalm, isSlow       it can stop at any point; it does not need every frame of the display
--   isSick               it was too much for its stomach

local Acts = require("./acts.luau")
local Art = require("./art.luau")
local Moves = require("./moves.luau")
local Stunts = require("./stunts.luau")

local body, flicker, isIn, stride = Acts.body, Acts.flicker, Acts.isIn, Acts.stride
local smooth, mix, width, height, inside = Moves.smooth, Moves.mix, Moves.width, Moves.height, Moves.inside
local landing, away, drawHanging, GRAVITY = Moves.landing, Moves.away, Moves.drawHanging, Moves.GRAVITY

local Ways = {}

Ways.inside, Ways.drawHeld = inside, Moves.drawHeld

-- Terminal speed under the parachute, and how far it sways to each side.
local GLIDE, SWAY = 118, 22
-- Falls longer than this open the parachute.
local HIGH = 330
-- Hitting a side faster than this goes through it; slower, it bounces.
local BREAKOUT = 1500
-- Thrown at the floor harder than this, it goes through the floor.
local CRASH = 2300

-- Inside walls it keeps this much of its speed at every hit, and hits the floor this many times.
local SPRING, WALLED_BOUNCES = 0.78, 6
-- Turning this many degrees on the way, or bumping into things this often, makes it sick.
local SICK_TURNS, SICK_BUMPS = 900, 6
-- How long a bump shows on its face, in seconds.
local OUCH = 0.28

-- Stars fly off the side it bumped with. `x` and `y` say where that is, seen from its middle.
local function drawBump(pen, bump, turn)
  local cos, sin = math.cos(math.rad(-turn)), math.sin(math.rad(-turn))
  local dx, dy = bump.x * cos - bump.y * sin, bump.x * sin + bump.y * cos
  local far = 20 + bump.age / OUCH * 9
  for i = -1, 1 do
    local spread = i * (5 + bump.age / OUCH * 9)
    pen.art(Art.STAR, 15.5 + dx * far - dy * spread, 9.5 + dy * far + dx * spread, 1)
  end
end

-- Thrown: it flies, tumbles, bounces off the sides and the floor, and leaves the screen if it was
-- thrown hard enough. `release` is
--   { x, y, vx, vy, turn }   how it starts out; `turn` only if it does not start upright
--   isLeaving                it means to leave: walls or no walls, it does
--   back                     makes the way back from above: back(x, world)
-- In a world with walls nothing gets out: it bounces off all four edges until it runs out of steam.
function Ways.toss(release, world)
  local x, y, vx, vy = release.x, release.y, release.vx, release.vy
  local bw, bh = width(world), height(world)
  local isWalled = world.hasWalls and not release.isLeaving
  local turn, roll, spun, fallen, bounces, bumps = release.turn or 0, 0, 0, 0, 0, 0
  local bump, hasLanded = nil, false
  local wasHurled = math.sqrt(vx * vx + vy * vy) > 700
  local spring = if isWalled then SPRING else 0.55
  local way = { name = "flying", land = landing() }

  local function bumpInto(nx, ny)
    bumps += 1
    bump = { x = nx, y = ny, age = 0 }
  end

  local function touchFloor()
    x, y = math.clamp(x, 0, world.w - bw), world.ground
    if vy < 420 or bounces >= (if isWalled then WALLED_BOUNCES else 3) then
      hasLanded, turn = true, 0
      way.isSick = spun > SICK_TURNS or bumps >= SICK_BUMPS
      return
    end
    bounces += 1
    vy *= if isWalled then -0.68 else -0.4
    vx *= if isWalled then 0.88 else 0.65
    turn, roll = 0, 0
    if isWalled then
      bumpInto(0, 1)
      -- A whole turn before it touches the floor again, so it always comes down on its feet.
      local air = -vy * 2 / GRAVITY
      roll = if air > 0.5 and math.abs(vx) > 160 then math.sign(vx) * 360 / air else 0
    end
  end

  local function tumble(dt)
    if bounces == 0 and wasHurled then
      roll = math.clamp(vx * 0.42, -760, 760)
    elseif bounces == 0 and turn ~= 0 then
      -- It gets its feet back under it.
      return math.sign(turn) * -math.min(math.abs(turn), 420 * dt)
    end
    return roll * dt
  end

  function way.step(dt)
    local wasAt = y
    vy += GRAVITY * dt
    x += vx * dt
    y += vy * dt
    if bump then
      bump.age += dt
      bump = if bump.age < OUCH then bump else nil
    end
    if isWalled and y < 0 and vy < 0 then
      -- No further out than the edge, or than where it was let go.
      y = math.min(0, wasAt)
      vy *= -spring
      bumpInto(0, -1)
    elseif y < -bh * 1.6 then
      -- Out through the roof. The harder it goes, the stranger the ride back.
      local isFar = vy < -1500 or release.vy < -3000
      way.next = away(if isFar then 1.3 else 0.8, x, -bh * 6, (release.back or Ways.backFromAbove(isFar))(x, world))
      return nil
    end
    local isOnWall = (x < 0 and vx < 0) or (x > world.w - bw and vx > 0)
    if isOnWall then
      if math.abs(vx) > BREAKOUT and not isWalled then
        way.next = Ways.leaveBySide(x, y, vx, vy, world)
        return nil
      end
      bumpInto(math.sign(vx), 0)
      x = math.clamp(x, 0, world.w - bw)
      vx *= -spring
      roll = -roll
    end
    -- Let go of half outside, it drifts back in on the way down.
    x += (math.clamp(x, 0, world.w - bw) - x) * math.min(1, dt * 9)
    if hasLanded then
      return nil
    end
    if y >= world.ground and vy > 0 then
      if release.vy > CRASH and bounces == 0 and not isWalled then
        way.next = Ways.fallThrough(x, y, vy, world)
        return nil
      end
      touchFloor()
      return { x = x, y = y, turn = turn }
    elseif vy > 0 then
      fallen += dt
      -- A long way down and nothing in a hurry: time to open the parachute.
      local isCalm = bounces == 0 and bumps == 0 and math.abs(vx) < 900 and math.abs(turn) < 30
      if isCalm and fallen > 0.16 and world.ground - y > HIGH then
        way.next = Ways.chute(x, y, vx, vy, world)
        return nil
      end
    end
    local change = tumble(dt)
    turn += change
    spun += math.abs(change)
    return { x = x, y = y, turn = turn }
  end

  function way.draw(pen, f, around)
    local isSick = spun > SICK_TURNS or bumps >= SICK_BUMPS
    Moves.drawHeld(pen, f, around, isSick, bump ~= nil)
    if bump then
      drawBump(pen, bump, turn)
    end
  end
  return way
end

-- ── From above: parachute ────────────────────────────────────────────────────

function Ways.chute(x, y, vx, vy, world)
  local age = 0
  local goal = inside(x + math.clamp(vx, -500, 500) * 0.35, world)
  local from = { x = x, y = y }
  local span = math.max(1, world.ground - y)

  return {
    name = "parachuting",
    step = function(dt)
      age += dt
      vy = mix(vy, GLIDE, 1 - math.exp(-dt * 6))
      y += vy * dt
      if y >= world.ground then
        return nil
      end
      local done = math.clamp((y - from.y) / span, 0, 1)
      local sway = math.min(1, (1 - done) * 2.4) * math.min(1, age)
      x = mix(from.x, goal, smooth(done))
      -- Close to an edge there is less room to sway.
      local room = math.clamp(math.min(x, world.w - width(world) - x), 0, SWAY)
      return {
        x = x + math.sin(age * 1.9) * room * sway,
        y = y,
        turn = math.cos(age * 1.9) * -8 * sway,
      }
    end,
    draw = function(pen, f, around)
      local size = math.min(3, math.floor(age * 14) + 1)
      pen.art(Art.CANOPY, 18 - 8 * size, -25 - 6 * size, size)
      if size == 3 then
        for _, cord in { { -5, 4 }, { 9, 6 }, { 26, 29 }, { 40, 31 } } do
          pen.line(cord[1], -25, cord[2], -3, "c")
        end
      end
      local isNear = world.ground - y < 90
      drawHanging(pen, f, around, { arms = { -8, -8 }, eyes = if isNear then "happy" else "open", look = { 0, 1 } })
    end,
    -- The cloth collapses on one side.
    land = landing(function(pen, f)
      if f > 9 then
        return
      end
      local rows = {}
      for i = 1, math.max(2, 6 - f // 2) do
        rows[i] = Art.CANOPY[i]
      end
      pen.within({ x = f * 3, y = f * 3.4, fade = 1 - f / 11 }, function()
        pen.art(rows, -6, -43, 3)
      end)
    end),
  }
end

function Ways.chuteFromAbove(x, world)
  return Ways.chute(inside(x, world), -height(world) * 1.4, 0, 200, world)
end

-- ── From above, thrown really hard: a flying saucer brings it back ───────────

local function drawSaucer(pen, f, lift)
  pen.art(Art.UFO, -6, -46 - lift, 3)
  for i = 0, 4 do
    if (f // 2 + i) % 3 == 0 then
      pen.box(-3 + i * 9, -34 - lift, 3, 3, "v")
    end
  end
end

-- Solid stripes sliding down: a beam of see-through light would not stay clean over any window.
local function drawBeam(pen, f, from, to)
  local gap = 5
  for y = from + f % gap, to - 1, gap do
    local reach = (y - from) / (to - from) * 12
    pen.box(8 - reach, y, 20 + reach * 2, 1, if y - from < (to - from) / 2 then "v" else "y")
  end
end

-- How it comes back after leaving through the roof: hurled or just thrown.
function Ways.backFromAbove(isFar)
  if isFar then
    return if math.random() < 0.6 then Ways.saucer else Stunts.meteor
  end
  return if math.random() < 0.65 then Ways.chuteFromAbove else Stunts.umbrellaFromAbove
end

function Ways.saucer(x, world)
  local goal = inside(x, world)
  local side = if goal > world.w / 2 then -1 else 1
  local hover = world.ground - 26 * world.unit
  local arrive, wait, lower = 1.7, 0.7, 1.5
  local age = 0

  return {
    name = "abducted",
    step = function(dt)
      age += dt
      if age < arrive then
        -- Swoops in from a corner, overshooting a little.
        local t = age / arrive
        local swing = math.sin(t * math.pi * 1.5) * (1 - t)
        return {
          x = goal + side * (1 - smooth(t)) * 620 - side * swing * 160,
          y = mix(-height(world) * 3, hover, smooth(math.min(1, t * 1.15))),
          turn = side * -10 * (1 - t) + math.sin(age * 9) * 2,
        }
      end
      local bob = math.sin(age * 4) * 3
      if age < arrive + wait then
        return { x = goal, y = hover + bob, turn = 0 }
      end
      local t = (age - arrive - wait) / lower
      if t >= 1 then
        return nil
      end
      return { x = goal, y = mix(hover + bob, world.ground, smooth(t)), turn = 0 }
    end,
    draw = function(pen, f, around)
      -- The saucer stays put while the beam lets its passenger down.
      local lift = math.clamp((age - arrive - wait) / lower, 0, 1) * 14
      if age > arrive * 0.8 then
        drawBeam(pen, f, -28 - lift, 26)
      end
      pen.within({ y = if age < arrive then -5 else 0 }, function()
        body(pen, around, {
          eyes = if age < arrive + wait then "wide" else "happy",
          arms = if flicker(f, 3) == 1 then { -6, -2 } else { -2, -6 },
          legs = stride(f // 2),
        })
      end)
      drawSaucer(pen, f, lift)
    end,
    -- And off it goes, in a blink.
    land = {
      frames = 26,
      room = 14,
      draw = function(pen, f, around)
        if f < 5 then
          drawSaucer(pen, f, 14 + math.min(2, f))
        elseif f < 9 then
          pen.box(18 - 24 / (f - 3), -58, 48 / (f - 3), 2, "w")
        elseif f < 13 then
          pen.art(Art.STAR, 15.5, -60, 1)
        end
        body(pen, around, {
          y = if f < 3 then 3 else 0,
          arms = if f > 9 then { 0, -6 - flicker(f, 3) * 4 } else { 0, 0 },
          eyes = if f > 9 then "happy" else "open",
          look = { 0, -1 },
        })
      end,
    },
  }
end

-- ── From below: periscope, then jetpack ──────────────────────────────────────

local function drawJet(pen, f, power)
  for side = 0, 1 do
    local x = if side == 0 then -4 else 33
    pen.art(Art.TANK, x, 5, 2)
    if power > 0.05 then
      pen.art(Art.FLAMES[(f + side) % 3 + 1], x, 15, 1 + power * 1.4)
    end
  end
end

function Ways.jetpack(x, world)
  local goal = inside(x, world)
  local peek, rumble = 2.7, 0.55
  local bh = height(world)
  local top = math.max(bh, world.ground - 340)
  local age, vy = 0, 0
  local y = world.h
  local stage = "peek"
  local power = 1

  return {
    name = "resurfacing",
    step = function(dt)
      age += dt
      if stage == "peek" then
        if age < peek + rumble then
          return { x = goal, y = world.h, turn = 0 }
        end
        stage, vy = "climb", -1050
      end
      if stage == "climb" then
        -- Full throttle, then it eases into a hover.
        vy = mix(vy, -60, 1 - math.exp(-dt * 2.4))
        y += vy * dt
        power = math.clamp(-vy / 700, 0.35, 1)
        if y <= top or vy > -90 then
          stage = "descend"
        end
      else
        -- Coming down it runs out of fuel in little coughs.
        local cough = math.sin(age * 7)
        vy = mix(vy, if cough > 0.2 then 90 else 230, 1 - math.exp(-dt * 5))
        power = if cough > 0.2 then 0.7 else 0.15
        y += vy * dt
        if y >= world.ground then
          return nil
        end
      end
      local sway = math.min(1, (world.ground - y) / 120)
      return { x = goal + math.sin(age * 3.1) * 12 * math.max(0, sway), y = y, turn = math.sin(age * 3.1 + 1) * 5 * math.max(0, sway) }
    end,
    draw = function(pen, f, around)
      if stage == "peek" then
        -- Its body is below the edge; only the periscope shows.
        local t = age / peek
        local up = 26 * smooth(math.clamp(math.min(t * 6, (1 - t) * 8), 0, 1))
        if t < 1 then
          local isLeft = isIn(t, 0.28, 0.55)
          local isBlinking = isIn(t, 0.55, 0.6) or isIn(t, 0.2, 0.24)
          pen.within({ x = if isLeft then -4 else 4, isFlipped = isLeft }, function()
            pen.art(if isBlinking then Art.PERISCOPE_SHUT else Art.PERISCOPE, 11, -up, 3)
          end)
        else
          for i = 0, 5 do
            local puff = (f + i * 3) % 7
            pen.within({ fade = 1 - puff / 8 }, function()
              pen.box(4 + i * 5 + (i - 2.5) * puff * 0.6, -3 - puff * 1.6, 4, 4, if i % 2 == 0 then "g" else "w")
            end)
          end
        end
        return
      end
      drawJet(pen, f, power)
      body(pen, around, {
        eyes = if stage == "climb" then "wide" else "happy",
        arms = if stage == "climb" then { 3, 3 } else { -2, -2 },
        legs = if flicker(f, 4) == 1 then { 0, 1, 1, 0 } else { 1, 0, 0, 1 },
        look = { 0, if stage == "climb" then -1 else 1 },
      })
    end,
    -- The tanks drop to the sides.
    land = landing(function(pen, f)
      if f > 9 then
        return
      end
      pen.within({ fade = 1 - f / 10 }, function()
        pen.art(Art.TANK, -4 - f * 2, 5 + math.min(9, f * 2), 2)
        pen.art(Art.TANK, 33 + f * 2, 5 + math.min(9, f * 2), 2)
      end)
    end),
  }
end

-- Falls out through the bottom edge, whether it was dropped there or thrown at it.
function Ways.fallThrough(x, y, vy, world)
  vy = math.max(vy, 260)
  return {
    name = "falling_out",
    next = away(0.7, x, world.h, Ways.jetpack(x, world)),
    step = function(dt)
      vy += GRAVITY * dt
      y += vy * dt
      return if y < world.h + height(world) then { x = x, y = y, turn = 0 } else nil
    end,
    draw = function(pen, f, around)
      Ways.drawHeld(pen, f, around, false)
    end,
  }
end

-- ── By the sides: paper plane, or a shy peek ─────────────────────────────────

function Ways.leaveBySide(x, y, vx, vy, world)
  local way = math.sign(vx)
  local bw = width(world)
  return {
    name = "flying",
    next = away(0.6, if way > 0 then world.w + bw else -bw * 2, y, Ways.plane(way, world)),
    step = function(dt)
      vy += GRAVITY * 0.4 * dt
      x += vx * dt
      y += vy * dt
      return if x > -bw * 1.5 and x < world.w + bw * 0.5 then { x = x, y = y, turn = 0 } else nil
    end,
    draw = function(pen, f, around)
      Ways.drawHeld(pen, f, around, false)
    end,
  }
end

-- Leaves by one side, comes back by the other, gliding. `way` is 1 flying right, -1 flying left.
function Ways.plane(way, world)
  local bw = width(world)
  local entry = if way > 0 then -bw * 1.6 else world.w + bw * 0.6
  local goal = inside(world.w * (0.5 + way * (math.random() * 0.3 - 0.05)), world)
  local span = math.abs(goal - entry)
  local approach = math.min(world.ground * 0.55, 420)
  local x, y = entry, world.ground - approach

  return {
    name = "gliding",
    step = function(dt)
      local left = math.clamp((goal - x) * way / span, 0, 1)
      x += way * math.max(170, math.min(820, span * 0.8) * math.min(1, 0.22 + left * 1.8)) * dt
      left = math.clamp((goal - x) * way / span, 0, 1)
      if left <= 0 then
        return nil
      end
      -- It dives first and levels out before touching down.
      local before = y
      y = world.ground - approach * left * (0.35 + 0.65 * left)
      local slope = math.deg(math.atan2((y - before) / math.max(dt, 0.001), 480))
      return { x = x, y = y, turn = math.clamp(slope, -22, 22) * way }
    end,
    draw = function(pen, f, around)
      pen.within({ isFlipped = way < 0 }, function()
        body(pen, around, {
          isSitting = true,
          arms = if flicker(f, 3) == 1 then { -7, 0 } else { -3, 0 },
          eyes = "happy",
        })
        pen.art(Art.PLANE, -7, 15, 2)
        for i, at in { 6, 14, 24 } do
          pen.box(-16 - (f * 5 + i * 7) % 16, at, 5 + i * 2, 1, "w")
        end
      end)
    end,
    land = landing(function(pen, f)
      if f < 7 then
        pen.within({ isFlipped = way < 0 }, function()
          pen.within({ x = f * 6, y = -f, fade = 1 - f / 8 }, function()
            pen.art(Art.PLANE, -7, 15, 2)
          end)
        end)
      end
    end),
  }
end

-- Dropped past a side: it looks around the edge, hides, and tiptoes back in. `side` is -1 or 1.
function Ways.peek(side, world)
  local bw = width(world)
  local hidden = if side < 0 then -bw - 4 else world.w + 4
  local shown = if side < 0 then -bw * 0.45 else world.w - bw * 0.55
  local goal = inside(if side < 0 then 70 else world.w - bw - 70, world)
  local age = 0
  -- { until, from, to }
  local plan = {
    { 0.9, hidden, hidden },
    { 1.3, hidden, shown },
    { 2.5, shown, shown },
    { 2.7, shown, hidden },
    { 3.3, hidden, hidden },
    { 3.6, hidden, shown },
    { 4.3, shown, shown },
    { 5.7, shown, goal },
  }
  return {
    name = "peeking",
    step = function(dt)
      age += dt
      local since = 0
      for _, leg in plan do
        if age < leg[1] then
          local t = (age - since) / (leg[1] - since)
          return { x = mix(leg[2], leg[3], smooth(t)), y = world.ground, turn = 0 }
        end
        since = leg[1]
      end
      return nil
    end,
    draw = function(pen, f, around)
      local isWalking = age > 4.3
      pen.within({ isFlipped = side > 0 }, function()
        body(pen, around, {
          isTurned = isWalking,
          legs = if isWalking then stride(f) else nil,
          eyes = if f % 19 < 2 then "shut" elseif isWalking then "happy" else "wide",
          look = if isWalking then nil else { if flicker(f, 7) == 1 then 1 else -1, 0 },
          y = if isWalking then flicker(f, 2) else 0,
        })
      end)
    end,
  }
end

-- ── On its own ───────────────────────────────────────────────────────────────

-- Strolls to another spot on the ground. `pace` is in units per second.
function Ways.walk(fromX, toX, world, pace)
  local x = fromX
  local way = if toX > fromX then 1 else -1
  local speed = (pace or 30) * world.unit
  local isRunning = (pace or 30) > 50
  return {
    name = if isRunning then "running" else "strolling",
    -- On its feet all along, so it can stop at any point.
    isCalm = true,
    isSlow = not isRunning,
    step = function(dt)
      x += way * speed * dt
      return if (toX - x) * way > 0 then { x = x, y = world.ground, turn = 0 } else nil
    end,
    draw = function(pen, f, around)
      pen.within({ isFlipped = way < 0 }, function()
        body(pen, around, {
          isTurned = true,
          legs = if isRunning then (if f % 2 == 0 then { 4, 0, 4, 0 } else { 0, 4, 0, 4 }) else stride(f),
          arms = if isRunning then { -5, -5 } else { flicker(f, 2), 1 - flicker(f, 2) },
          y = flicker(f, 2),
          eyes = if f % 53 < 2 then "shut" elseif isRunning then "happy" else "open",
        })
        if isRunning then
          pen.box(-4 - (f % 3) * 3, 20, 3, 2, "z")
        end
      end)
    end,
  }
end

-- A hand pump, with the balloon on its hose.
local function drawPump(pen, isDown, art, size)
  local handle = if isDown then 9 else 2
  pen.box(43, handle, 2, 12 - handle, "g")
  pen.box(39, handle - 2, 10, 2, "h")
  pen.box(41, 10, 6, 12, "r")
  pen.box(41, 10, 2, 12, "q")
  pen.box(38, 22, 12, 2, "h")
  pen.line(47, 20, 54, 18, "h")
  pen.art(art, 55 - #art[1] * size / 2, 18 - #art * size, size)
end

-- Pumps up a balloon, crosses the screen hanging from it, and lets go up there.
function Ways.balloon(fromX, toX, world, isLoved)
  local stroke, strokes, tie = 0.42, 3, 0.3
  local ready = stroke * strokes
  local rise = math.min(world.ground - height(world) * 2.4, 300 + math.random() * 260)
  local full = if isLoved then Art.HEART else Art.BALLOONS[3]
  local drift = math.max(2.5, math.abs(toX - fromX) / 130)
  -- The pump goes on the side with room for it.
  local isFlipped = fromX > world.w / 2
  local age = 0
  local x, y = fromX, world.ground
  local way = { name = "ballooning" }

  function way.step(dt)
    age += dt
    local t = age - ready - tie
    if t < 0 then
      return { x = x, y = y, turn = 0 }
    end
    local done = t / drift
    if done >= 1 then
      way.next = Ways.toss({ x = x, y = y, vx = 0, vy = -120 }, world)
      return nil
    end
    x = mix(fromX, toX, smooth(done)) + math.sin(t * 1.7) * 14 * math.min(1, t)
    y = world.ground - rise * smooth(math.min(1, done * 1.8)) + math.sin(t * 2.3) * 8 * math.min(1, t)
    return { x = x, y = y, turn = math.cos(t * 1.7) * 6 * math.min(1, t * 2) }
  end

  function way.draw(pen, f, around)
    pen.within({ isFlipped = isFlipped }, function()
      local stage = math.floor(age / stroke)
      if stage < strokes then
        -- Every stroke makes it bigger.
        local isDown = (age % stroke) / stroke < 0.5
        local size = if stage == 0 then 2 else 3
        drawPump(pen, isDown, Art.BALLOONS[math.min(2, stage + 1)], if stage == 2 then 4 else size)
        return body(pen, around, {
          y = if isDown then 3 else 0,
          arms = { 1, if isDown then 1 else -5 },
          eyes = if isDown then "shut" else "open",
          look = { 1, 0 },
        })
      end
      -- Off the hose, and up it goes until the string is tight.
      local up = math.clamp((age - ready) / tie, 0, 1)
      pen.line(32, math.round(mix(12, -16, up)), 33, -1, "c")
      pen.art(full, mix(44.5, 22, up), mix(-6, -39, up), 3)
      drawHanging(pen, f, around, { arms = { 0, -7 }, eyes = if up < 1 then "wide" else "happy", look = { 0, -1 } })
    end)
  end
  return way
end

-- ── Letting go ───────────────────────────────────────────────────────────────

-- What happens when you let go of it at `release` { x, y, vx, vy, edge }. `edge` is the edge of the
-- screen the pointer was pushing against, if any: the pointer cannot go further, but you clearly
-- meant to. With `staysPut` a gentle release simply leaves it where it is; the caller moves the
-- ground there.
function Ways.letGo(release, world, staysPut)
  local bw, bh = width(world), height(world)
  local cx, cy = release.x + bw / 2, release.y + bh / 2
  local speed = math.sqrt(release.vx * release.vx + release.vy * release.vy)
  local edge = release.edge
  if world.hasWalls then
    if staysPut and speed < 500 then
      return nil
    end
    -- Pushed under the floor, it pops back up.
    local isUnder = release.y > world.ground + 2
    return Ways.toss({
      x = release.x,
      y = release.y,
      vx = release.vx,
      vy = if isUnder then math.min(release.vy, -620) else release.vy,
    }, world)
  end
  if edge == "top" or (cy < bh * 0.25 and release.vy <= 300) then
    -- Pushed past the top edge.
    local isFar = release.vy < -2600
    return away(
      if isFar then 1.3 else 0.8,
      release.x,
      -bh * 6,
      Ways.backFromAbove(isFar)(release.x, world)
    )
  end
  if edge == "bottom" or cy > world.h - bh * 0.25 then
    return Ways.fallThrough(math.clamp(release.x, 0, world.w - bw), release.y, release.vy, world)
  end
  if edge ~= nil or cx < bw * 0.25 or cx > world.w - bw * 0.25 then
    local side = if cx < world.w / 2 then -1 else 1
    if release.vx * side > BREAKOUT * 0.6 then
      return Ways.leaveBySide(release.x, release.y, release.vx, release.vy, world)
    end
    return Ways.peek(side, world)
  end
  if staysPut and speed < 500 then
    return nil
  end
  return Ways.toss(release, world)
end

return Ways
