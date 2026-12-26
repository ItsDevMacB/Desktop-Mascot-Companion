--!nonstrict
-- Turns what the pen painted into controls: one box per rectangle, stacked in a column. Each one is
-- moved from its place in the stack to where it belongs, which is paint-only: nothing is laid out
-- again when the drawing changes.

local Boxes = {}

-- Noctalia drops the children a node has beyond 256, and turning around with a hat on takes more
-- than that.
local PER_COLUMN = 200

-- A column of that size with all the boxes in it. They always go in smaller ones, so it keeps its
-- shape when there are more or fewer of them.
function Boxes.column(width, height, boxes)
  local columns = {}
  for start = 1, #boxes, PER_COLUMN do
    table.insert(columns, ui.column({ align = "start" }, table.move(boxes, start, start + PER_COLUMN - 1, 1, {})))
  end
  return ui.column({ width = width, height = height, align = "start" }, columns)
end

-- `options`:
--   ratio   multiplies everything
--   down    lowers the whole drawing
--   scale   pixels of the display per pixel of the drawing: edges fall on whole ones
--   bleed   makes every box this much larger, for when the scale is not known
--
-- Returns a function that turns rectangles into boxes. It remembers the last drawing, and gives the
-- same box again for a rectangle that has not changed: making them is most of the work.
function Boxes.maker(options)
  local ratio, down, scale, bleed = options.ratio or 1, options.down or 0, options.scale or 1, options.bleed or 0
  local lastRects, lastNodes, lastTops = {}, {}, {}

  return function(rects)
    local nodes, tops, stacked = table.create(#rects), table.create(#rects), 0
    for i, r in rects do
      local left, top = (r.x * scale + 0.5) // 1 / scale, (r.y * scale + 0.5) // 1 / scale
      local height = ((r.y + r.h) * scale + 0.5) // 1 / scale - top + bleed
      local o = lastRects[i]
      tops[i] = stacked
      if
        o
        and lastTops[i] == stacked
        and (o.x == r.x and o.y == r.y and o.w == r.w and o.h == r.h)
        and (o.fill == r.fill and o.fade == r.fade)
      then
        nodes[i] = lastNodes[i]
      else
        nodes[i] = ui.box({
          width = (((r.x + r.w) * scale + 0.5) // 1 / scale - left + bleed) * ratio,
          height = height * ratio,
          fill = r.fill,
          radius = 0,
          opacity = r.fade,
          translateX = left * ratio,
          translateY = (top + down - stacked) * ratio,
        })
      end
      stacked += height
    end
    lastRects, lastNodes, lastTops = rects, nodes, tops
    return nodes
  end
end

return Boxes
