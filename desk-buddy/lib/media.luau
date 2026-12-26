--!nonstrict
-- Tells music from video using what the media player says about itself.

local Media = {}

-- Sites, matched against the address of what is playing. The first match wins.
local SITES = {
  { "music.youtube.", "music" },
  { "open.spotify.", "music" },
  { "soundcloud.", "music" },
  { "deezer.", "music" },
  { "tidal.", "music" },
  { "bandcamp.", "music" },
  { "music.apple.", "music" },
  { "music.amazon.", "music" },
  { "mixcloud.", "music" },
  { "audiomack.", "music" },
  { "pandora.", "music" },
  { "qobuz.", "music" },
  { "tunein.", "music" },
  { "iheart.", "music" },
  { "radio.garden", "music" },
  { "youtube.", "video" },
  { "youtu.be", "video" },
  { "netflix.", "video" },
  { "twitch.", "video" },
  { "vimeo.", "video" },
  { "primevideo.", "video" },
  { "disneyplus.", "video" },
  { "crunchyroll.", "video" },
  { "hbomax.", "video" },
  { "hulu.", "video" },
  { "dailymotion.", "video" },
}

-- Players that only do one thing, matched against their bus name, identity and desktop entry.
local VIDEO_PLAYERS = {
  "mpv", "vlc", "celluloid", "totem", "showtime", "haruna", "smplayer", "dragonplayer", "kodi", "jellyfin",
  "freetube", "stremio", "clapper", "plex", "parole", "netflix", "primevideo", "disney", "crunchyroll", "hulu",
  "hbomax", "zunevideo", "mpc-", "potplayer",
}
local BROWSERS = {
  "firefox", "chrom", "brave", "vivaldi", "opera", "edge", "zen", "librewolf", "floorp", "helium", "plasma-browser",
  "epiphany", "falkon", "browser", "thorium", "waterfox",
}

-- A music video is still music: nobody eats popcorn to a lyric video.
local SONG_HINTS = {
  "official audio", "official video", "official live", "music video", "video oficial", "audio oficial",
  "videoclip", "lyric", "visualizer", "full album", "playlist", "lo-fi", "lofi", "remix", "karaoke", "unplugged",
  "(letra", "[letra", "con letra", "(feat", "[feat", "(ft", "[ft", "(cover", "(acoustic", "(acústic",
  "(live)", "[live]", "(live at", "(live from", "(live in", "(live on", "(live version", "(en vivo", "[en vivo",
  "greatest hits", "grandes éxitos", "grandes Éxitos", "grandes exitos", "megamix", "mix 20", "dj set", "dj mix",
  "music session",
  "music for", "relaxing music", "música para", "mÚsica para", "musica para",
}
local AUDIO_FILES = { "%.mp3$", "%.flac$", "%.ogg$", "%.opus$", "%.m4a$", "%.wav$", "%.aac$" }

local function mentions(text, words)
  for _, word in words do
    if text:find(word, 1, true) then
      return true
    end
  end
  return false
end

-- "Somebody - Song", in the channel of that same somebody.
local function isByItsArtist(title, artist)
  local name = artist:gsub("%s*of+icial.*$", "")
  return name ~= "" and title:sub(1, #name + 3) == name .. " - "
end

local function isSong(player)
  local title, artist = (player.title or ""):lower(), (player.artists and player.artists[1] or ""):lower()
  if artist:find("vevo", 1, true) or artist:find(" - topic", 1, true) or isByItsArtist(title, artist) then
    return true
  end
  -- Only a song comes out of a record.
  return (player.album or "") ~= "" or mentions(title, SONG_HINTS)
end

local function isAudioFile(url)
  for _, ending in AUDIO_FILES do
    if url:find(ending) then
      return true
    end
  end
  return false
end

-- "music", "video", or nil when nothing is playing. Takes the table of noctalia.mediaPlayer().
function Media.kindOf(player)
  if player == nil or player.status ~= "Playing" then
    return nil
  end
  local url = (player.url or ""):lower()
  for _, site in SITES do
    if url:find(site[1], 1, true) then
      return if site[2] == "video" and isSong(player) then "music" else site[2]
    end
  end
  local who = table.concat({ player.busName or "", player.identity or "", player.desktopEntry or "" }, " "):lower()
  if mentions(who, VIDEO_PLAYERS) then
    return if isAudioFile(url) or (player.album or "") ~= "" then "music" else "video"
  end
  if mentions(who, BROWSERS) then
    -- Browsers rarely say where the sound comes from.
    return if isSong(player) then "music" else "video"
  end
  return "music"
end

-- The beginning of a text that may be of any length, without cutting a letter in half.
function Media.shortened(text, bytes)
  if #text <= bytes then
    return text
  end
  local whole = text:sub(1, bytes):gsub("[\xC0-\xFF][\x80-\xBF]*$", "")
  return whole .. "…"
end

return Media
