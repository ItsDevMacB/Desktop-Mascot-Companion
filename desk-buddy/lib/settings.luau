--!nonstrict
-- The settings, as every script reads them.
--
-- A plugin cannot write its own, and Noctalia builds panels and layers anew after every change of
-- the configuration. So what is changed in the panel stays in the shared state while it is open: a
-- draft that everybody uses at once and that service.luau saves when the panel closes.
--
-- The draft is { [key] = { value, was } }, `was` being what the configuration said at the time.

local Settings = {}

local DRAFT = "draft"

local function spelled(value)
  return string.lower(tostring(value))
end

-- The change that a draft has for a key. It holds for as long as the configuration is still what it
-- was: if it is not, either the change is saved or something else has been chosen since.
local function changeOf(draft, key)
  local change = if type(draft) == "table" then draft[key] else nil
  local isValid = type(change) == "table" and change.was == spelled(noctalia.getConfig(key))
  return if isValid then change else nil
end

function Settings.get(key)
  local change = changeOf(noctalia.state.get(DRAFT), key)
  return if change then change.value else noctalia.getConfig(key)
end

function Settings.change(key, value)
  local draft = table.clone(noctalia.state.get(DRAFT) or {})
  draft[key] = { value = value, was = spelled(noctalia.getConfig(key)) }
  noctalia.state.set(DRAFT, draft)
end

-- The changes that are still to be saved, as { [key] = value }, or nil when there are none. Those
-- that no longer hold, or change nothing, leave the draft.
function Settings.settle()
  local draft = noctalia.state.get(DRAFT)
  if draft == nil then
    return nil
  end
  local kept, values, isShorter = {}, {}, false
  for key in draft do
    local change = changeOf(draft, key)
    if change and spelled(change.value) ~= change.was then
      kept[key], values[key] = change, change.value
    else
      isShorter = true
    end
  end
  if next(kept) == nil then
    Settings.forgetDraft()
    return nil
  end
  if isShorter then
    noctalia.state.set(DRAFT, kept)
  end
  return values
end

function Settings.forgetDraft()
  noctalia.state.set(DRAFT, nil)
end

function Settings.watch(fn)
  noctalia.state.watch(DRAFT, fn)
end

return Settings
