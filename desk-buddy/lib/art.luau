--!nonstrict
-- Colours and letter-drawn sprites: each letter is an ink, a dot is a hole.

local Art = {}

Art.INKS = {
  -- Coat, its shaded side, and the eyes.
  o = "#d97757",
  a = "#be684d",
  k = "#20110a",
  -- Reds: shade, base, light, shine.
  q = "#8c1d31",
  r = "#c2384a",
  e = "#d9636a",
  p = "#f4b3a6",
  -- Paper: light and shade.
  c = "#fbf4e2",
  d = "#cdbf9c",
  -- White, sky, cloud, deep blue.
  w = "#ffffff",
  s = "#a9dcff",
  z = "#c4d5f2",
  b = "#274a86",
  -- Greys.
  g = "#b4b8c2",
  h = "#7d828e",
  -- Brass, wood, green, flame.
  y = "#f5cd55",
  n = "#7a4f34",
  v = "#9be3a8",
  f = "#ff8a3c",
}

Art.HEART = { ".rr.ee.", "rrrreep", "rrrrrre", "qrrrrrr", ".qrrrr.", "..qrr..", "...q..." }

Art.CANOPY = {
  ".....qdrrce.....",
  "...qqddrrccee...",
  "..qqddrrrrccee..",
  ".qqqddrrrrcceee.",
  "qqqdddrrrrccceee",
  "q.qd.dr..rc.ce.e",
}

-- The balloon, from the moment it comes out to the size that lifts.
Art.BALLOONS = {
  { "re", "qr" },
  { ".re.", "rrpe", "qrrr", ".qr." },
  { "..rre..", ".rrrpe.", "rrrrppe", "rrrrrre", "qrrrrrr", "qqrrrr.", ".qqrr..", "...q..." },
}

Art.PLANE = {
  "cc.....................",
  "cccccc.................",
  ".cccccccccc............",
  "..cccccccccccccc.......",
  "...dddddcccccccccccc...",
  "....dddddddddddccccccc.",
  "......bbbddddddddd.....",
  "........bbbddd.........",
  "..........bd...........",
}

Art.UFO = {
  "......ssss......",
  ".....sswsss.....",
  "....sswsssss....",
  ".gggggggggggggg.",
  "ghyhhyhhyhhyhhyg",
  "..hhhhhhhhhhhh..",
}

Art.PERISCOPE = { "yyyyy", "yksky", "yyyyy", "..yy.", "..yn.", "..yn.", "..yn.", "..yn.", "..yn.", "..yn." }
Art.PERISCOPE_SHUT = { "yyyyy", "ykkky", "yyyyy", "..yy.", "..yn.", "..yn.", "..yn.", "..yn.", "..yn.", "..yn." }
Art.TANK = { ".r.", "ggh", "ggh", "ggh", "hhh" }
-- Flames of the jetpack point down; a fire on the desk points up.
Art.FLAMES = { { "fyf", "fyf", ".f." }, { "fyf", ".f.", ".f." }, { "fyf", "fyf", "fyf", ".f." } }
Art.FIRE = { { "...f.", ".f.ff", "fffyf", "fyyyf" }, { ".f...", "ff.f.", "fyfff", "fyyyf" }, { "..f..", "f.ff.", "ffyff", "fyyyf" } }

Art.MUG = { "wwwww..", "wwwwwww", "wrwrw.w", "wrrrwww", "wwrww..", ".www..." }
Art.BERET = { "....q...", ".rrrrre.", "qrrrrrre" }
Art.NIGHTCAP = { ".......w", ".bbbbb.b", "bbbbbbbb", "wwwwwwww" }
Art.CLOUD = { "....www.....", "..wwwwwwww..", ".wwwwwwwwww.", "wwwwwwwwwwww", "zwwwzzwwwwwz", ".zz...zzzz.." }
Art.CLOUD_TOP = { "....www.....", "..wwwwwwww.." }
Art.BRUSH = { "....ww", "...nww", "..nn..", ".nn...", "nn...." }
Art.SHADES = { "kkkkkkkk", "kkk.kkkk", "kkk..kkk" }
Art.GLASSES_3D = { "wwwwwwww", "wrrwwbbw", "wrrwwbbw" }
Art.SPYGLASS = { "......nnn", "....yynnn", "..nnyynn.", "yynnyy...", "yynn.....", "y........" }
Art.POPCORN = { ".wy.w.", "wywwyw", "rwrwrw", "rwrwrw", ".wrwr.", ".wrwr." }
Art.FAN = { ".rprpr.", "rprprpr", ".rprpr.", "..rpr..", "...n...", "...n..." }
Art.BUG = { "k...k", ".kkk.", "rrkrr", "rkrkr", "rrkrr", "k.k.k" }
Art.BUTTERFLY = {
  { "ss.ss", "sswss", ".sks.", "ss.ss" },
  { ".s.s.", ".sws.", ".sks.", ".s.s." },
}
Art.BATTERY = { "wwwwwww.", "wr....ww", "wr....ww", "wwwwwww." }
Art.BATTERY_EMPTY = { "wwwwwww.", "w.....ww", "w.....ww", "wwwwwww." }
Art.BANG = { "rr", "rr", "rr", "..", "rr" }

Art.NOTES = {
  { "..ww", "..w.", "..w.", "www.", "www." },
  { ".wwwww", ".w...w", ".w...w", "ww..ww", "ww..ww" },
}
Art.ZED = { "wwww", "..w.", ".w..", "wwww" }
Art.CHECK = { ".....v", "....vv", "v..vv.", "vvvv..", ".vv..." }
Art.STAR = { "..y..", "..y..", "yywyy", "..y..", "..y.." }

Art.BOW = { "yyy....yyy", "y.yy..yy.f", "yy.yyyy.ff", ".yyyyyfff.", "...yyff..." }
Art.GEAR = { "g.g.g", ".ggg.", "gghgg", ".ggg.", "g.g.g" }

-- What flies out of the laptop: < / > { } =
Art.GLYPHS = {
  { "..s", ".s.", "s..", ".s.", "..s" },
  { "..w", "..w", ".w.", "w..", "w.." },
  { "s..", ".s.", "..s", ".s.", "s.." },
  { ".yy", ".y.", "y..", ".y.", ".yy" },
  { "yy.", ".y.", "..y", ".y.", "yy." },
  { "...", "www", "...", "www", "..." },
}

local function channel(hex, from)
  return tonumber(hex:sub(from, from + 1), 16) or 0
end

-- The inks with another coat; the shaded side is the same colour, a bit darker. The coat is a hex
-- colour or the name of a colour of the theme, which `colorOf` turns into one.
function Art.inksFor(coat, colorOf)
  if type(coat) == "string" and coat ~= "" and not coat:match("^#") then
    coat = if colorOf then colorOf(coat) else nil
  end
  if type(coat) ~= "string" or not coat:match("^#%x%x%x%x%x%x") then
    return Art.INKS
  end
  local inks = table.clone(Art.INKS)
  inks.o = coat:sub(1, 7)
  inks.a = string.format(
    "#%02x%02x%02x",
    math.floor(channel(coat, 2) * 0.88),
    math.floor(channel(coat, 4) * 0.87),
    math.floor(channel(coat, 6) * 0.88)
  )
  return inks
end

return Art
