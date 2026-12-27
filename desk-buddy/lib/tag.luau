--!nonstrict
-- The little tag over its head with what it is up to: a spinner and a word, in letters three
-- pixels wide. Text drawn by the pen, like everything else, so it is as crisp as the pet.

local Wardrobe = require("./wardrobe.luau")

local Tag = {}

local LETTERS = {
  A = { ".#.", "#.#", "###", "#.#", "#.#" },
  B = { "##.", "#.#", "##.", "#.#", "##." },
  C = { ".##", "#..", "#..", "#..", ".##" },
  D = { "##.", "#.#", "#.#", "#.#", "##." },
  E = { "###", "#..", "##.", "#..", "###" },
  F = { "###", "#..", "##.", "#..", "#.." },
  G = { ".##", "#..", "#.#", "#.#", ".##" },
  H = { "#.#", "#.#", "###", "#.#", "#.#" },
  I = { "#", "#", "#", "#", "#" },
  J = { "..#", "..#", "..#", "#.#", ".#." },
  K = { "#.#", "#.#", "##.", "#.#", "#.#" },
  L = { "#..", "#..", "#..", "#..", "###" },
  M = { "#...#", "##.##", "#.#.#", "#...#", "#...#" },
  N = { "#..#", "##.#", "#.##", "#..#", "#..#" },
  O = { "###", "#.#", "#.#", "#.#", "###" },
  P = { "##.", "#.#", "##.", "#..", "#.." },
  Q = { "###", "#.#", "#.#", "###", "..#" },
  R = { "##.", "#.#", "##.", "#.#", "#.#" },
  S = { ".##", "#..", ".#.", "..#", "##." },
  T = { "###", ".#.", ".#.", ".#.", ".#." },
  U = { "#.#", "#.#", "#.#", "#.#", "###" },
  V = { "#.#", "#.#", "#.#", "#.#", ".#." },
  W = { "#...#", "#...#", "#.#.#", "##.##", "#...#" },
  X = { "#.#", "#.#", ".#.", "#.#", "#.#" },
  Y = { "#.#", "#.#", ".#.", ".#.", ".#." },
  Z = { "###", "..#", ".#.", "#..", "###" },
  ["0"] = { ".#.", "#.#", "#.#", "#.#", ".#." },
  ["1"] = { ".#", "##", ".#", ".#", ".#" },
  ["2"] = { "##.", "..#", ".#.", "#..", "###" },
  ["3"] = { "##.", "..#", ".#.", "..#", "##." },
  ["4"] = { "#.#", "#.#", "###", "..#", "..#" },
  ["5"] = { "###", "#..", "##.", "..#", "##." },
  ["6"] = { ".##", "#..", "###", "#.#", "###" },
  ["7"] = { "###", "..#", "..#", ".#.", ".#." },
  ["8"] = { "###", "#.#", "###", "#.#", "###" },
  ["9"] = { "###", "#.#", "###", "..#", "##." },
  ["."] = { ".", ".", ".", ".", "#" },
  ["%"] = { "#.#", "..#", ".#.", "#..", "#.#" },
}

-- Opens and closes, like the one in the terminal.
local SPINNER = {
  { ".....", ".....", "..#..", ".....", "....." },
  { ".....", "..#..", ".###.", "..#..", "....." },
  { "..#..", "..#..", "#####", "..#..", "..#.." },
  { "#.#.#", ".###.", "#####", ".###.", "#.#.#" },
  { "..#..", ".#.#.", "#.#.#", ".#.#.", "..#.." },
}
local TURN = { 1, 2, 3, 4, 5, 4, 3, 2 }

local PAD, ROWS = 2, 5

function Tag.knows(letter)
  return LETTERS[letter] ~= nil
end

-- 66 seconds is "1M 6S".
function Tag.elapsed(seconds)
  if seconds < 60 then
    return `{seconds}S`
  elseif seconds < 3600 then
    return `{seconds // 60}M {seconds % 60}S`
  end
  return `{seconds // 3600}H {seconds % 3600 // 60}M`
end

-- How many units wide a word is, without the space after its last letter.
function Tag.widthOf(word)
  local width = -1
  for i = 1, #word do
    local letter = LETTERS[word:sub(i, i)]
    width += if letter then #letter[1] + 1 else 3
  end
  return math.max(0, width)
end

-- Where to hang it so that it never covers its face or its hat, however high the act takes them.
-- `top` is the lowest it may be.
function Tag.over(act, hat, top)
  return math.min(top, -Wardrobe.heightOf(hat) - (act.lift or 0) - ROWS - PAD * 2)
end

-- Hangs over the middle of its body, `top` units over (that is, negative) its head. `room` is how
-- many units of screen there are to the left and to the right of its body: it keeps inside.
function Tag.draw(pen, word, f, top, room)
  local wide = #SPINNER[1][1] + 2 + Tag.widthOf(word)
  local x = math.round(18 - wide / 2)
  if room then
    x = math.min(x, math.floor(36 + room.right) - wide - PAD)
    x = math.max(x, math.ceil(-room.left) + PAD)
  end
  pen.box(x - PAD, top - PAD + 1, wide + PAD * 2, ROWS + PAD * 2 - 2, "k")
  pen.box(x - PAD + 1, top - PAD, wide + PAD * 2 - 2, ROWS + PAD * 2, "k")
  pen.art(SPINNER[TURN[f // 2 % #TURN + 1]], x, top, 1, "o")
  x += #SPINNER[1][1] + 2
  for i = 1, #word do
    local letter = LETTERS[word:sub(i, i)]
    if letter then
      pen.art(letter, x, top, 1, "c")
      x += #letter[1] + 1
    else
      x += 3
    end
  end
end

return Tag
