--!nonstrict
-- Follows the hand that is dragging it: how fast it goes, how much it swings, and whether it has
-- been spun around until it got dizzy.

local Hand = {}

-- The speed at release is measured over this much of the movement, in milliseconds.
local MEMORY = 90
-- Holding still this long before letting go means dropping it, not throwing it.
local STILL = 70
-- Slower than this there is no heading worth measuring, in pixels per second.
local MIN_SPEED = 220
-- Two turns and a quarter within a few seconds make it dizzy.
local SICK_AFTER = math.pi * 4.5
-- Sharper than this is shaking it back and forth, not going around.
local REVERSAL = 2.5
local FORGET = 0.4
-- Swing under the hand, in degrees.
local MAX_SWING, SWING_PER_SPEED = 30, 0.02
local STIFFNESS, DAMPING = 140, 9

local function wrapped(angle)
  return (angle + math.pi) % (math.pi * 2) - math.pi
end

-- (x, y) is the pointer and (petX, petY) its own position when it was grabbed. Times are in ms.
function Hand.new(x, y, petX, petY, t)
  local hand = { x = petX, y = petY, pointerX = x, pointerY = y, isSick = false, swing = 0 }
  local trail = { { x = x, y = y, t = t } }
  local heading, spin = nil, 0
  local swingSpeed = 0

  local function turnBy(dx, dy, dt)
    if math.sqrt(dx * dx + dy * dy) / dt * 1000 < MIN_SPEED then
      return
    end
    local now = math.atan2(dy, dx)
    local change = if heading then wrapped(now - heading) else 0
    if math.abs(change) < REVERSAL then
      spin += change
    end
    heading = now
    if math.abs(spin) > SICK_AFTER then
      hand.isSick = true
    end
  end

  function hand.move(px, py, at)
    local last = trail[#trail]
    if at <= last.t then
      last.x, last.y = px, py
    else
      turnBy(px - last.x, py - last.y, at - last.t)
      table.insert(trail, { x = px, y = py, t = at })
    end
    while #trail > 2 and at - trail[2].t > MEMORY do
      table.remove(trail, 1)
    end
    hand.pointerX, hand.pointerY = px, py
    hand.x, hand.y = petX + px - x, petY + py - y
  end

  -- Speed in pixels per second as seen at time `at`.
  function hand.speed(at)
    local first, last = trail[1], trail[#trail]
    if #trail < 2 or at - last.t > STILL then
      return 0, 0
    end
    local span = math.max(last.t - first.t, 8) / 1000
    return (last.x - first.x) / span, (last.y - first.y) / span
  end

  -- Lets time pass: it swings like a pendulum and slowly forgets the turns.
  function hand.step(dt, at)
    local vx = hand.speed(at)
    local goal = math.clamp(vx * SWING_PER_SPEED, -MAX_SWING, MAX_SWING)
    swingSpeed += ((goal - hand.swing) * STIFFNESS - swingSpeed * DAMPING) * dt
    hand.swing += swingSpeed * dt
    spin *= math.exp(-dt * FORGET)
  end

  return hand
end

return Hand
