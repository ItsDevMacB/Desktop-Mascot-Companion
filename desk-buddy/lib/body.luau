--!nonstrict
-- The buddy's body on its 12 x 8 grid, facing front or three-quarters.
--
-- A pose is a table with any of:
--   y         how far the body sinks towards the feet, in units (breathing, crouching)
--   isTurned  three-quarters, looking right
--   arms      { left, right } drop of each arm; negative raises it
--   legs      { 4 numbers } lift of each leg
--   eyes      "open" | "shut" | "wide" | "happy" | "dizzy" | "fierce"
--   look      { x, y } where the eyes point
--   isSitting, isBlushing, hasPhones
--   hasHat, hasGlasses   the act puts its own on (see wardrobe.luau)

local Body = {}

-- How far down the top of its head is in a pose.
function Body.topOf(pose)
  return (pose.y or 0) + (if pose.isSitting then Body.SEAT else 0)
end

local CROSS = { "k.k", ".k.", "k.k" }
local REST = { 0, 0 }
local FEET = { 0, 0, 0, 0 }
-- How far it sinks when it sits down.
Body.SEAT = 5

local function drawEye(pen, x, y, eyes, isRight)
  if eyes == "shut" then
    pen.box(x - 0.5, y + 2, 4, 1, "k")
  elseif eyes == "happy" then
    pen.box(x, y, 3, 1, "k")
    pen.box(x - 1, y + 1, 1, 2, "k")
    pen.box(x + 3, y + 1, 1, 2, "k")
  elseif eyes == "dizzy" then
    pen.art(CROSS, x - 0.5, y - 0.5, 4 / 3)
  elseif eyes == "wide" then
    pen.box(x - 0.5, y - 1, 4, 5, "k")
    pen.box(x + 1.5, y, 1, 1, "w")
  elseif eyes == "fierce" then
    -- Slanted brows: it means business.
    pen.box(x, y + 1, 3, 2, "k")
    pen.box(if isRight then x else x + 1.5, y, 1.5, 1, "k")
    pen.box(if isRight then x + 2 else x - 1, y - 1, 2, 1, "k")
  else
    pen.box(x, y, 3, 3, "k")
  end
end

local function drawFront(pen, pose, y)
  local arms, legs, look = pose.arms or REST, pose.legs or FEET, pose.look or REST
  local feet = if pose.isSitting then 4 else 9
  for i, x in { 6, 12, 21, 27 } do
    pen.box(x, 24 - feet, 3, feet - legs[i], "o")
  end
  pen.box(0, y + 6 + arms[1], 7, 6, "o")
  pen.box(29, y + 6 + arms[2], 7, 6, "o")
  pen.box(6, y, 24, 18, "o")
  if pose.isBlushing then
    pen.box(7, y + 7, 3, 2, "e")
    pen.box(26, y + 7, 3, 2, "e")
  end
  drawEye(pen, 9 + look[1], y + 3 + look[2], pose.eyes, false)
  drawEye(pen, 24 + look[1], y + 3 + look[2], pose.eyes, true)
  if pose.hasPhones then
    pen.box(6, y - 2, 24, 2, "k")
    pen.box(4, y - 1, 4, 3, "k")
    pen.box(28, y - 1, 4, 3, "k")
    pen.box(3, y + 1, 4, 6, "r")
    pen.box(29, y + 1, 4, 6, "r")
  end
end

local function drawTurned(pen, pose, y)
  local arms, legs, look = pose.arms or REST, pose.legs or FEET, pose.look or REST
  -- The far arm peeks out above the near one, in shade.
  pen.box(28, y + 7 + arms[1], 8, 6, "a")
  for i, x in { 5, 11, 20, 26 } do
    local ink = if i == 1 then "a" else "o"
    pen.box(x + 1, 16, 3, 4 - legs[i], ink)
    pen.box(x, 20 - legs[i], 3, 4, ink)
  end
  pen.box(6, y, 6, 18, "a")
  pen.box(12, y, 18, 18, "o")
  pen.box(26, y + 10 + arms[2], 9, 6, "o")
  if pose.isBlushing then
    -- Outside of the eyes, as from the front: between them it would pass for a mouth.
    pen.box(12, y + 8, 3, 2, "e")
    pen.box(29, y + 8, 1, 2, "e")
  end
  drawEye(pen, 15 + look[1], y + 4 + look[2], pose.eyes, false)
  drawEye(pen, 27 + look[1], y + 4 + look[2], pose.eyes, true)
  if pose.hasPhones then
    pen.box(9, y - 2, 18, 2, "k")
    pen.box(8, y - 1, 3, 4, "k")
    pen.box(6, y + 2, 6, 7, "r")
  end
end

function Body.draw(pen, pose)
  local y = Body.topOf(pose)
  if pose.isTurned then
    drawTurned(pen, pose, y)
  else
    drawFront(pen, pose, y)
  end
end

return Body
