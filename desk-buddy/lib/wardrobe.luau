--!nonstrict
-- What you dress it up in: a hat, a pair of glasses, or both. They go on top of any pose, so they
-- follow it everywhere it goes. Something new to wear is one more entry here, its name in the
-- settings and its label in the translations.

local Body = require("./body.luau")
local Pen = require("./pen.luau")

local Wardrobe = {}

-- The names, in the order the settings and the panel list them.
Wardrobe.HATS = { "cap", "beanie", "tophat", "crown", "sombrero", "party", "santa" }
Wardrobe.GLASSES = { "round", "square", "shades", "hearts", "monocle" }

-- Every letter is two units wide. The middle of the row goes over the middle of its head, plus
-- `x`, and the last `over` rows come down over its forehead.
local HATS = {
  cap = {
    x = 2,
    over = 1,
    rows = {
      "....rrrr......",
      "..rrreerrr....",
      ".rrrrrrrrrr...",
      ".qrrrrrrrrr...",
      ".qqqqqqqqqqqqq",
    },
  },
  beanie = {
    x = 0,
    over = 1,
    rows = {
      ".....ww.....",
      "....wwww....",
      "...bbsbbs...",
      "..bbsbbsbb..",
      ".bbsbbsbbsb.",
      "wzwwzwwzwwzw",
    },
  },
  tophat = {
    x = 0,
    over = 0,
    rows = {
      "...hkkkkk...",
      "...hkkkkk...",
      "...hkkkkk...",
      "...hkkkkk...",
      "...qrrrrr...",
      ".hkkkkkkkkk.",
    },
  },
  crown = {
    x = 0,
    over = 0,
    rows = {
      "y...yy...y",
      "yy.yyyy.yy",
      "yyyyyyyyyy",
      "yryysyyryy",
      "ffffffffff",
    },
  },
  sombrero = {
    x = 0,
    over = 1,
    rows = {
      ".......yy.......",
      "......yyyy......",
      ".....yyyyyy.....",
      ".....rvwrvw.....",
      "yy.yyyyyyyyyy.yy",
      ".yyyyyyyyyyyyyy.",
      "..ffffffffffff..",
    },
  },
  party = {
    x = 0,
    over = 0,
    rows = {
      ".....w.....",
      "....wyw....",
      ".....s.....",
      "....sss....",
      "....pss....",
      "...sspss...",
      "...ssssp...",
      "..psssspss.",
    },
  },
  santa = {
    x = 0,
    over = 1,
    rows = {
      ".....rrrr.....",
      "...rrrrrrrr...",
      "..rrrrrrqrrr..",
      ".rrrrrrrq.rrr.",
      ".rrrrrrrrq.www",
      "wwwwwwwwwwwwww",
      ".zwwzwwzwwz.w.",
    },
  },
}

-- One lens, a letter per unit; each goes over the middle of an eye. Holes let the eye show.
local RING = { ".kkkkk.", "kk...kk", "k.....k", "k.....k", "k.....k", "kk...kk", ".kkkkk." }
local GLASSES = {
  round = { left = RING, right = RING, ink = "k" },
  square = {
    left = { "kkkkkkk", "kkkkkkk", "k.....k", "k.....k", "k.....k", "kkkkkkk" },
    right = { "kkkkkkk", "kkkkkkk", "k.....k", "k.....k", "k.....k", "kkkkkkk" },
    ink = "k",
    -- Mended with tape, as they should.
    tape = "w",
  },
  shades = {
    left = { "kkkkkkkkk", "khhkkkkkk", "khkkkkkkk", "kkkkkkkkk", ".kkkkkkk.", "..kkkkk.." },
    right = { "kkkkkkkkk", "khhkkkkkk", "khkkkkkkk", "kkkkkkkkk", ".kkkkkkk.", "..kkkkk.." },
    ink = "k",
  },
  hearts = {
    left = { ".rrr.rrr.", "rpprrrrrr", "rprrrrrrr", "rrrrrrrrr", ".rrrrrrr.", "..rrrrr..", "...rrr...", "....r...." },
    right = { ".rrr.rrr.", "rpprrrrrr", "rprrrrrrr", "rrrrrrrrr", ".rrrrrrr.", "..rrrrr..", "...rrr...", "....r...." },
    ink = "q",
  },
  monocle = {
    right = { ".yyyyy.", "yy...yy", "y.....y", "y.....y", "y.....y", "yy...yy", ".yyyyy." },
    ink = "y",
    hasChain = true,
  },
}

-- The middle of each eye, from the front and turned (see body.luau), and the top of the face.
local EYES = {
  front = { left = 10.5, right = 25.5, down = 4.5, back = 6 },
  turned = { left = 16.5, right = 28.5, down = 5.5, back = 6 },
}

local function drawLens(pen, rows, x, y)
  if rows then
    pen.art(rows, x - #rows[1] / 2, y - #rows / 2, 1)
  end
end

local function drawGlasses(pen, pair, pose, top)
  local eyes = if pose.isTurned then EYES.turned else EYES.front
  local y = top + eyes.down
  if pair.left then
    -- The bridge, and the arm that goes back to its ear.
    pen.box(eyes.left + 3, y - 1, eyes.right - eyes.left - 6, 1, pair.ink)
    pen.box(eyes.back, y - 1, eyes.left - 3 - eyes.back, 1, pair.ink)
    if pair.tape then
      pen.box((eyes.left + eyes.right) / 2 - 1.5, y - 2, 3, 3, pair.tape)
    end
  end
  drawLens(pen, pair.left, eyes.left, y)
  drawLens(pen, pair.right, eyes.right, y)
  if pair.hasChain then
    for i = 0, 4 do
      pen.box(eyes.right + 3 + (if i % 2 == 0 then 0 else 1), y + 2 + i * 2, 1, 1, pair.ink)
    end
  end
end

-- How many units a hat sticks out over its head; nothing if there is no such hat.
function Wardrobe.heightOf(hat)
  local it = HATS[hat]
  return if it then (#it.rows - it.over) * 2 else 0
end

-- Puts on what it wears, `{ hat, glasses }`, over a body already painted in that pose.
function Wardrobe.draw(pen, wears, pose)
  local top = Body.topOf(pose)
  local pair, hat = GLASSES[wears.glasses], HATS[wears.hat]
  if pair and not pose.hasGlasses then
    drawGlasses(pen, pair, pose, top)
  end
  if hat and not pose.hasHat then
    pen.art(hat.rows, 18 + hat.x - #hat.rows[1], top - Wardrobe.heightOf(wears.hat), 2)
  end
end

-- What a portrait shows, in units: this much above the top of its head and this much below.
local PORTRAIT = { hat = { above = 16, below = 8 }, glasses = { above = 1, below = 14 } }
local PORTRAIT_W = 34

-- Its head with one thing on, or bare, for a menu to show. Returns the rectangles, measured from
-- the corner of the picture, and how wide and tall the picture is.
function Wardrobe.portrait(kind, name, inks, unit)
  local pen = Pen.new(unit, inks)
  -- Arms down, out of the picture.
  Body.draw(pen, { arms = { 12, 12 } })
  Wardrobe.draw(pen, { [kind] = name }, {})
  local frame = PORTRAIT[kind]
  local left = (Pen.SHEET.x + (Pen.BODY.w - PORTRAIT_W) / 2) * unit
  local top = (Pen.SHEET.y - frame.above) * unit
  local width, height = PORTRAIT_W * unit, (frame.above + frame.below) * unit
  local rects = {}
  for _, r in pen.rects do
    local x, y = r.x - left, r.y - top
    local h = math.min(r.h, height - y)
    if h > 0 then
      table.insert(rects, { x = x, y = y, w = r.w, h = h, fill = r.fill, fade = r.fade })
    end
  end
  return rects, width, height
end

return Wardrobe
