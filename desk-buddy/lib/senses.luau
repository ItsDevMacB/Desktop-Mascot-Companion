--!nonstrict
-- Turns what the service notices into what it feels like doing. All times are in milliseconds.

local Senses = {}

-- ── Keys: only how many wrote something, never which ones ───────────────────────

-- This many presses in this time mean you are typing, and not just closing a window.
local TYPING_PRESSES, TYPING_WINDOW = 10, 3500
-- And they have to be spread over at least this long: a burst is a password or a game, not writing.
local TYPING_SPAN = 1200
-- It closes the laptop after this long without a key.
local TYPING_REST = 4000
-- A streak this long sets the keyboard on fire.
local STREAK = 60000
local SPARK_EVERY = 260
local SPARK_LIFE = 1900
-- The presses come together, this often. They are played one by one until the next ones come.
local BATCH = 500

local function younger(list, now, age)
  local kept = {}
  for _, item in list do
    if now - item.t < age then
      table.insert(kept, item)
    end
  end
  return kept
end

function Senses.newKeys()
  local keys = { count = 0 }
  local recent, sparks = {}, {}
  local batch = { amount = 0, t = -math.huge }
  local startedAt, lastSpark = nil, -math.huge
  local glyph = 0

  local function addSpark(now)
    if now - lastSpark < SPARK_EVERY then
      return
    end
    lastSpark = now
    glyph += 1
    sparks = younger(sparks, now, SPARK_LIFE)
    table.insert(sparks, { t = now, n = glyph })
  end

  function keys.press(amount, now)
    keys.count += amount
    batch = { amount = amount, t = now }
    recent = younger(recent, now, TYPING_WINDOW)
    table.insert(recent, { t = now, amount = amount })
    for i = 0, amount - 1 do
      addSpark(now + i * BATCH / amount)
    end
    local total = 0
    for _, press in recent do
      total += press.amount
    end
    if startedAt == nil and total >= TYPING_PRESSES and now - recent[1].t >= TYPING_SPAN then
      startedAt = now
    end
  end

  function keys.isTyping(now)
    if startedAt ~= nil and now - batch.t > TYPING_REST then
      startedAt = nil
      recent = {}
    end
    return startedAt ~= nil
  end

  -- What the typing mood needs to know, with ages in frames of `frameMs`.
  function keys.look(now, frameMs)
    local flying = {}
    for _, spark in sparks do
      if now >= spark.t then
        table.insert(flying, { n = spark.n, age = math.floor((now - spark.t) / frameMs) })
      end
    end
    local gap = BATCH / math.max(1, batch.amount)
    local played = math.clamp(math.floor((now - batch.t) / gap) + 1, 0, batch.amount)
    return {
      taps = keys.count - batch.amount + played,
      tapAge = math.floor((now - batch.t - (played - 1) * gap) / frameMs),
      heat = if startedAt then math.clamp((now - startedAt) / STREAK, 0, 1) else 0,
      sparks = flying,
    }
  end

  return keys
end

-- ── Beat: follows the hits heard by the bar widget, or keeps time by itself ──

local DEFAULT_PERIOD = 60000 / 112
local MIN_PERIOD, MAX_PERIOD = 300, 900

function Senses.newBeat()
  local beat = {}
  local period = DEFAULT_PERIOD
  local base, since = 0, 0

  function beat.at(now)
    return base + math.max(0, now - since) / period
  end

  -- Heard a hit: that is where the beat falls, and the gap between hits is the tempo.
  function beat.hit(now)
    local gap = now - since
    local position = beat.at(now)
    if gap >= MIN_PERIOD and gap <= MAX_PERIOD then
      period += (gap - period) * 0.25
    end
    base, since = math.round(position), now
  end

  return beat
end

-- ── Mood ─────────────────────────────────────────────────────────────────────

-- What it feels like doing, or nil to follow its own routine. The order is the priority: what
-- needs you comes first, then what you are doing, then what the computer is doing.
function Senses.moodFor(world)
  if world.isUpdating then
    return "unwrap"
  elseif world.agent == "waiting" then
    return "sign"
  elseif world.isTyping then
    return "typing"
  elseif world.media == "video" then
    return "watch"
  elseif world.agent == "working" and world.job then
    -- Any music that is on, it listens to while it works.
    return world.job
  elseif world.media == "music" then
    return "dance"
  elseif world.isHot then
    return "swelter"
  elseif world.isAway then
    return "sleep"
  end
  return nil
end

return Senses
