--!nonstrict
-- Where the floor is: the bottom of the screen, or the top of whatever bar runs along it.

local Floor = {}

-- The settings of a bar on this output. An override comes whole, under the name of the connector or
-- part of the description of the monitor it is for.
local function settingsOn(bar, output)
  for match, override in bar.monitor or {} do
    if match == output.name or (output.description or ""):find(match, 1, true) then
      return override
    end
  end
  return bar
end

-- Height taken by the bars of `list` (tables as in the `bar.<name>` settings) along the bottom of
-- `output`. A bar that hides by itself is not something to stand on.
function Floor.barHeight(list, output)
  local height = 0
  for _, bar in list do
    local settings = settingsOn(bar, output)
    local isThere = settings.enabled ~= false and not settings.auto_hide and not settings.smart_auto_hide
    if isThere and settings.position == "bottom" then
      height = math.max(height, (tonumber(settings.thickness) or 0) + (tonumber(settings.margin_edge) or 0))
    end
  end
  return height
end

return Floor
