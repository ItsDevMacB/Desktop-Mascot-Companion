--!nonstrict
-- The pen: collects "paint a rectangle here" calls as a flat list of pixel-aligned rects.
-- It knows nothing about Noctalia, so the drawing code can be tested on its own.
--
-- Everything it paints is solid and falls on whole pixels, tilted too. Compositors that blur what
-- is behind a layer do it wherever the layer is not fully see-through, usually with the wallpaper:
-- a soft edge or a faint shape over a dark window would get a pale halo.
--
-- Noctalia stops a script that takes more than 25 ms, and looks at the clock on every call and on
-- every turn of a loop, which costs far more than the arithmetic. So here the sums are written out
-- where they are needed, sprites are cut into boxes once, and what did not change is not redone.

local Pen = {}

-- It lives on a grid of 12 x 8 cells of 3 units each, which leaves room for half steps.
Pen.BODY = { w = 36, h = 24 }
-- The sheet it is drawn on, and where the body's corner sits in it: headroom for the parachute
-- and the saucer, sides for what it pulls out, and a little below its feet.
Pen.SHEET = { w = 120, h = 100, x = 42, y = 66 }

-- The order in which the pixels of a fading sprite go.
local DITHER = { { 0, 8, 2, 10 }, { 12, 4, 14, 6 }, { 3, 11, 1, 9 }, { 15, 7, 13, 5 } }
local SOLID = 16

local UNITS = { small = 2, medium = 3, large = 4, huge = 6 }

-- Pixels per unit for the `size` setting.
function Pen.unitFor(size)
  return UNITS[size] or UNITS.medium
end

-- ── Sprites ──────────────────────────────────────────────────────────────────

-- Cuts a sprite into boxes, { x, y, w, h, letter } in letters: runs of the same one, joined with
-- the same run on the row above. `level` of every 16 pixels are left; the rest are holes.
local function cut(rows, level)
  local boxes, above = {}, {}
  for j, row in rows do
    local thresholds, here = DITHER[j % 4 + 1], {}
    local open, start = ".", 1
    for i = 1, #row + 1 do
      local letter = if i <= #row and thresholds[i % 4 + 1] < level then string.sub(row, i, i) else "."
      if letter ~= open then
        if open ~= "." then
          local box = above[start]
          if box and box.letter == open and box.w == i - start then
            box.h += 1
          else
            box = { x = start - 1, y = j - 1, w = i - start, h = 1, letter = open }
            table.insert(boxes, box)
          end
          here[start] = box
        end
        open, start = letter, i
      end
    end
    above = here
  end
  return boxes
end

-- Every sprite is cut once for each level, the first time it is needed.
local cuts = setmetatable({}, { __mode = "k" })

local function cutsOf(rows, level)
  local levels = cuts[rows]
  if not levels then
    levels = {}
    cuts[rows] = levels
  end
  if not levels[level] then
    levels[level] = cut(rows, level)
  end
  return levels[level]
end

-- ── Turning ──────────────────────────────────────────────────────────────────

local EPSILON = 1e-7

-- The same drawing turned `degrees` clockwise around the middle of its body, in cells of one unit:
-- pixel art turns pixel by pixel. A row of cells gets the ones whose middle falls inside the turned
-- box, and equal rows are joined, so it takes few more boxes than upright.
function Pen.turned(rects, degrees, unit)
  local angle = math.rad(degrees)
  local cos, sin = math.cos(angle), math.sin(angle)
  -- Straight up or lying on its side, one of them is nothing.
  local isUpright, isLying = math.abs(sin) < 1e-9, math.abs(cos) < 1e-9
  local px, py = Pen.SHEET.x + Pen.BODY.w / 2, Pen.SHEET.y + Pen.BODY.h / 2
  local turned = {}
  for _, r in rects do
    local x0, y0, x1, y1 = r.x / unit, r.y / unit, (r.x + r.w) / unit, (r.y + r.h) / unit
    local cx, cy = (x0 + x1) / 2 - px, (y0 + y1) / 2 - py
    local halfW = (math.abs(cos) * (x1 - x0) + math.abs(sin) * (y1 - y0)) / 2
    local halfH = (math.abs(sin) * (x1 - x0) + math.abs(cos) * (y1 - y0)) / 2
    local midX, midY = px + cx * cos - cy * sin, py + cx * sin + cy * cos
    local first, last = math.floor(midX - halfW) - 1, math.ceil(midX + halfW) + 1
    local open = nil
    for row = math.ceil(midY - halfH - 0.5 - EPSILON), math.floor(midY + halfH - 0.5 + EPSILON) do
      -- Where the middle of column 0 of this row was before turning, and from there along the row
      -- the columns that were between the sides of the box, and between its top and its bottom.
      local dy = row + 0.5 - py
      local u, v = px + (0.5 - px) * cos + dy * sin, py - (0.5 - px) * sin + dy * cos
      local from, to = first, last
      if not isLying then
        local a, b = (x0 - u) / cos, (x1 - u) / cos
        from = math.max(from, math.ceil(math.min(a, b) - EPSILON))
        to = math.min(to, math.ceil(math.max(a, b) - EPSILON) - 1)
      elseif u < x0 or u >= x1 then
        to = from - 1
      end
      if not isUpright then
        local a, b = (v - y0) / sin, (v - y1) / sin
        from = math.max(from, math.ceil(math.min(a, b) - EPSILON))
        to = math.min(to, math.ceil(math.max(a, b) - EPSILON) - 1)
      elseif v < y0 or v >= y1 then
        to = from - 1
      end
      if from > to then
        open = nil
      elseif open and open.x == from * unit and open.w == (to - from + 1) * unit then
        open.h += unit
      else
        open = { x = from * unit, y = row * unit, w = (to - from + 1) * unit, h = unit, fill = r.fill, fade = r.fade }
        table.insert(turned, open)
      end
    end
  end
  return turned
end

-- Whether two drawings are the same one.
function Pen.isSame(rects, others)
  if #rects ~= #others then
    return false
  end
  for i, r in rects do
    local o = others[i]
    if r.x ~= o.x or r.y ~= o.y or r.w ~= o.w or r.h ~= o.h or r.fill ~= o.fill or r.fade ~= o.fade then
      return false
    end
  end
  return true
end

-- ── The pen ──────────────────────────────────────────────────────────────────

function Pen.new(unit, inks)
  local pen = { rects = {} }
  local left, top, fade, isFlipped = 0, 0, 1, false

  -- A rectangle, in units from the corner of its body. A fading one shrinks towards its middle.
  function pen.box(x, y, w, h, ink, opacity)
    if fade < 1 then
      if fade <= 0.02 then
        return
      end
      x, y, w, h = x + w * (1 - fade) / 2, y + h * (1 - fade) / 2, w * fade, h * fade
    end
    local at = Pen.SHEET.x + (if isFlipped then Pen.BODY.w - x - left - w else x + left)
    local down = Pen.SHEET.y + y + top
    local x0, y0 = (at * unit + 0.5) // 1, (down * unit + 0.5) // 1
    local width, height = ((at + w) * unit + 0.5) // 1 - x0, ((down + h) * unit + 0.5) // 1 - y0
    if width > 0 and height > 0 then
      table.insert(pen.rects, { x = x0, y = y0, w = width, h = height, fill = inks[ink], fade = opacity or 1 })
    end
  end

  -- With an opacity, it is the only see-through paint there is. Only for tinting what is already
  -- painted solid: over nothing, a compositor that blurs behind layers would show a pale patch.
  pen.glaze = pen.box

  -- A letter sprite; every letter is `size` units wide. `ink` repaints all of it in one colour, and
  -- `edge` makes it that much thicker on every side. A fading sprite loses more and more of its pixels.
  function pen.art(rows, x, y, size, ink, edge)
    edge = edge or 0
    local level = math.clamp(math.ceil(fade * SOLID - 0.5), 0, SOLID)
    local side = if isFlipped then Pen.SHEET.x + Pen.BODY.w - x - left else Pen.SHEET.x + x + left
    local ceiling = Pen.SHEET.y + y + top
    for _, c in cutsOf(rows, level) do
      local at = (if isFlipped then side - (c.x + c.w) * size else side + c.x * size) - edge
      local down = ceiling + c.y * size - edge
      local x0, y0 = (at * unit + 0.5) // 1, (down * unit + 0.5) // 1
      local width = ((at + c.w * size + 2 * edge) * unit + 0.5) // 1 - x0
      local height = ((down + c.h * size + 2 * edge) * unit + 0.5) // 1 - y0
      if width > 0 and height > 0 then
        table.insert(pen.rects, { x = x0, y = y0, w = width, h = height, fill = inks[ink or c.letter], fade = 1 })
      end
    end
  end

  -- A white sprite that floats by itself. Its dark edge keeps it in sight over a white page.
  function pen.float(rows, x, y, size)
    pen.art(rows, x, y, size, "k", size / 2)
    pen.art(rows, x, y, size)
  end

  -- A one-unit line, in as few boxes as its slope allows.
  function pen.line(x0, y0, x1, y1, ink)
    local steps = math.max(1, math.ceil(math.max(math.abs(x1 - x0), math.abs(y1 - y0))))
    local fromX, fromY = math.round(x0), math.round(y0)
    local toX, toY = fromX, fromY
    for i = 1, steps + 1 do
      local x, y = math.round(x0 + (x1 - x0) * i / steps), math.round(y0 + (y1 - y0) * i / steps)
      if i > steps or (x ~= fromX and y ~= fromY) then
        pen.box(math.min(fromX, toX), math.min(fromY, toY), math.abs(toX - fromX) + 1, math.abs(toY - fromY) + 1, ink)
        fromX, fromY = x, y
      end
      toX, toY = x, y
    end
  end

  -- Whatever `paint` draws is shifted, faded or mirrored.
  function pen.within(change, paint)
    local l, t, a, m = left, top, fade, isFlipped
    left += change.x or 0
    top += change.y or 0
    fade *= math.clamp(change.fade or 1, 0, 1)
    if change.isFlipped then
      isFlipped = not isFlipped
    end
    paint()
    left, top, fade, isFlipped = l, t, a, m
  end

  function pen.clear()
    pen.rects = {}
  end

  return pen
end

return Pen
