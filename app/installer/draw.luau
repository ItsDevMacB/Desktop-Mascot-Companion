-- Prints the rectangles of one frame of the pet, as its own scripts draw it, one per line:
-- "x y w h #rrggbb opacity". Run by make.py: luau draw.luau -a ACT FRAME UNIT COAT
local Acts = require("./lib/acts")
local Art = require("./lib/art")
local Brain = require("./lib/brain")
local Pen = require("./lib/pen")

local name, frame, unit, coat = ...
local act = Brain.find(name) or Acts.stand
local pen = Pen.new(tonumber(unit), Art.inksFor(coat))
act.draw(pen, tonumber(frame), {
  look = { 0, 0 },
  sparks = {},
  heat = 0,
  taps = 0,
  tapAge = 0,
  wears = { hat = "none", glasses = "none" },
})
for _, r in pen.rects do
  print(r.x, r.y, r.w, r.h, r.fill, r.fade)
end
