--!nonstrict
-- What there is to know of a version: whether it is newer than another, what its manifest says and
-- whether Noctalia can bring it. None of it does anything by itself.

local Release = {}

-- The branch that `noctalia msg plugins update` brings, so what it says there is what you get.
Release.ADDRESS = "https://raw.githubusercontent.com/ItsDevMacB/Desktop-Mascot-Companion/main/desk-buddy/plugin.toml"
-- The end of the address of that repository, however it is written.
local REPOSITORY = "/desktop-mascot-companion"

-- No manifest is longer than this, in bytes, and no version either.
local LONGEST_MANIFEST, LONGEST_VERSION = 64 * 1024, 16
-- What this version asks of Noctalia, and what it is known to have if it can open files (5.6.0).
local OWN_API, OPENING_API = 52, 56

-- { 1, 2, 0 }, or nil if it is anything but three numbers.
local function numbersOf(version)
  if type(version) ~= "string" or #version > LONGEST_VERSION then
    return nil
  end
  local major, minor, patch = version:match("^(%d+)%.(%d+)%.(%d+)$")
  return if major then { tonumber(major), tonumber(minor), tonumber(patch) } else nil
end

function Release.isVersion(version)
  return numbersOf(version) ~= nil
end

function Release.isNewer(version, other)
  local a, b = numbersOf(version), numbersOf(other)
  if not a or not b then
    return false
  end
  for i = 1, 3 do
    if a[i] ~= b[i] then
      return a[i] > b[i]
    end
  end
  return false
end

-- { version, api } from the text of a plugin.toml, or nil if that is not what it is.
function Release.read(text)
  if type(text) ~= "string" or #text > LONGEST_MANIFEST then
    return nil
  end
  -- Only what goes before the first table is about the plugin itself.
  local whole = "\n" .. text
  local head = whole:match("^(.-)\n%s*%[") or whole
  local version = head:match('\nversion[ \t]*=[ \t]*"([^"\n]*)"')
  local api = tonumber(head:match("\nplugin_api[ \t]*=[ \t]*(%d+)"))
  return if Release.isVersion(version) and api then { version = version, api = api } else nil
end

-- Noctalia does not say which plugin API it has: this is the least that it has for sure.
function Release.apiOf(host)
  return if host.openPath then OPENING_API else OWN_API
end

local function isOurs(location)
  local address = string.lower(tostring(location)):gsub("/+$", ""):gsub("%.git$", "")
  return address:sub(-#REPOSITORY) == REPOSITORY
end

-- The name of the source to update, or nil when it cannot be done from here: only what comes from the
-- git repository can. `dir` is where the plugin is, and `plugins` that section of the settings.
function Release.sourceOf(dir, plugins)
  local name = tostring(dir):match("/plugins/materialized/([^/]+)/[^/]+/?$")
  local sources = if type(plugins) == "table" then plugins.source else nil
  if not name or type(sources) ~= "table" then
    return nil
  end
  for _, source in sources do
    if source.name == name and source.kind == "git" and isOurs(source.location) then
      return name
    end
  end
  return nil
end

return Release
