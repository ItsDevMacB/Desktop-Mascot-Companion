--!nonstrict
-- The trips that go by a name, as the panel and the IPC know them, and the ones it starts and ends
-- its life on the screen with. Each one begins where it stands. See ways.luau for what a way is.

local Moves = require("./moves.luau")
local Stunts = require("./stunts.luau")
local Ways = require("./ways.luau")

local width, height, inside, GRAVITY = Moves.width, Moves.height, Moves.inside, Moves.GRAVITY

local Trips = {}

-- A spot between `near` and `far` pixels away, on the side with more room more often than not, and
-- always on that side when the other one is too short.
local function somewhere(x, world, near, far)
  local left, right = x - inside(0, world), inside(world.w, world) - x
  local isRight = math.random() * (left + right) < right
  if (if isRight then right else left) < near then
    isRight = right > left
  end
  local distance = near + math.random() * (far - near)
  return inside(if isRight then x + distance else x - distance, world)
end

local TRIPS = {}

function TRIPS.stroll(x, _y, world)
  return Ways.walk(x, somewhere(x, world, 90, 420), world, 26)
end

function TRIPS.run(x, _y, world)
  return Ways.walk(x, somewhere(x, world, 300, world.w), world, 66)
end

function TRIPS.balloon(x, _y, world)
  if world.ground < height(world) * 5 then
    return TRIPS.stroll(x, _y, world)
  end
  return Ways.balloon(x, somewhere(x, world, 200, world.w * 0.7), world, math.random() < 0.2)
end

-- Jumps out through the top, just hard enough to leave.
function TRIPS.parachute(x, y, world)
  local speed = math.sqrt(2 * GRAVITY * (y + height(world) * 1.8)) + 160
  return Ways.toss({ x = x, y = y, vx = 0, vy = -speed, isLeaving = true, back = Ways.chuteFromAbove }, world)
end

function TRIPS.saucer(x, y, world)
  return Ways.toss({ x = x, y = y, vx = 0, vy = -4600, isLeaving = true, back = Ways.saucer }, world)
end

function TRIPS.meteor(x, y, world)
  return Ways.toss({ x = x, y = y, vx = 0, vy = -4600, isLeaving = true, back = Stunts.meteor }, world)
end

function TRIPS.flip(x, _y, world)
  return Stunts.flip(x, world)
end

function TRIPS.umbrella(x, _y, world)
  return Stunts.umbrella(x, somewhere(x, world, 200, world.w * 0.5), world)
end

function TRIPS.cape(x, _y, world)
  return Stunts.cape(x, somewhere(x, world, world.w * 0.35, world.w * 0.8), world)
end

function TRIPS.skate(x, _y, world)
  return Stunts.skate(x, somewhere(x, world, world.w * 0.3, world.w), world)
end

function TRIPS.chase(x, _y, world)
  return Stunts.chase(x, somewhere(x, world, world.w * 0.3, world.w * 0.7), world)
end

function TRIPS.climb(x, _y, world)
  return Stunts.climb(x, world, Ways.toss)
end

-- Runs off through the nearest side.
function Trips.exit(x, world)
  local bw = width(world)
  return Ways.walk(x, if x + bw / 2 > world.w / 2 then world.w + bw * 0.6 else -bw * 1.6, world, 74)
end

-- Out through the nearest side and back, as if nobody had noticed.
function TRIPS.peek(x, _y, world)
  local side = if x + width(world) / 2 > world.w / 2 then 1 else -1
  local way = Trips.exit(x, world)
  way.next = Ways.peek(side, world)
  return way
end

-- Throws itself against everything. In a world without walls it brings its own.
function TRIPS.bounce(x, y, world)
  local walled = table.clone(world)
  walled.hasWalls = true
  local side = if x > world.w / 2 then -1 else 1
  return Ways.toss({ x = x, y = y, vx = side * (1500 + math.random() * 700), vy = -2300 }, walled)
end

function TRIPS.jetpack(x, y, world)
  return Ways.fallThrough(x, y, 0, world)
end

function TRIPS.plane(x, y, world)
  local side = if x > world.w / 2 then 1 else -1
  return Ways.leaveBySide(x, y, side * 2400, -500, world)
end

Trips.NAMES = {}
for name in TRIPS do
  table.insert(Trips.NAMES, name)
end
table.sort(Trips.NAMES)

-- Starts a trip by name, or nil when there is no such trip.
function Trips.start(name, x, y, world)
  local start = TRIPS[name]
  return if start then start(x, y, world) else nil
end

-- Runs out of the middle of the screen, `reach` pixels to each side of it, by the shortest way. Nil
-- if it is not standing there.
function Trips.aside(x, world, reach)
  local half = width(world) / 2
  local offset = x + half - world.w / 2
  if math.abs(offset) >= reach + half then
    return nil
  end
  local side = if offset < 0 then -1 else 1
  return Ways.walk(x, inside(world.w / 2 + side * (reach + half + world.unit) - half, world), world, 66)
end

-- How it shows up when it has not been around: any way of coming back will do.
function Trips.entrance(x, world)
  local options = {
    function() return Ways.chuteFromAbove(x, world) end,
    function() return Ways.jetpack(x, world) end,
    function() return Ways.plane(if x > world.w / 2 then 1 else -1, world) end,
    function() return Ways.peek(if x > world.w / 2 then 1 else -1, world) end,
    function() return Stunts.umbrellaFromAbove(x, world) end,
    function() return Stunts.meteor(x, world) end,
  }
  return options[math.random(#options)]()
end

return Trips
