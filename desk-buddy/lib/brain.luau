--!nonstrict
-- Decides what it does at every moment. Counts in frames and knows nothing about the screen.
--
-- Every frame it is told about the world through `ctx`:
--   hour      "day" | "night"
--   isLate    the small hours
--   right, left   free room on each side, in units
--   mood      the name of the mood the senses suggest, or nil
--   isWeak    the battery is running out
--   isQuiet   do not disturb: it stays asleep
--   pace      "minimal" | "low" | "medium" | "high": how often it does something on its own
--
-- It answers with a scene { act, since, isFlipped, name } or asks for a trip (see Brain.TRIPS).

local Acts = require("./acts.luau")
local Gifts = require("./gifts.luau")
local Jobs = require("./jobs.luau")
local Moods = require("./moods.luau")

local Brain = {}

local FPS = Acts.FPS
-- Rest between one thing and the next, in seconds, and how much longer or shorter it is at each pace.
local REST_MIN, REST_MAX = 2.5, 8
local PACES = { minimal = 14, low = 4.5, medium = 1, high = 0.2 }
-- A mood has to be wanted for this long to start, and lasts at least this long.
local SETTLE, HOLD = 4, FPS
-- This many taps in this many frames make it dizzy.
local DIZZY_TAPS, DIZZY_WINDOW = 5, FPS * 4
local NAP = FPS * 25

-- Trips weigh more than any single act: a pet that stays in one place looks like a sticker.
-- None of these leaves the screen.
Brain.TRIPS = {
  "stroll", "stroll", "stroll", "run", "balloon", "flip", "skate", "umbrella", "cape", "climb", "chase",
}

local function shuffled(list)
  local deck = table.clone(list)
  for i = #deck, 2, -1 do
    local j = math.random(i)
    deck[i], deck[j] = deck[j], deck[i]
  end
  return deck
end

local function find(name)
  local act = Acts[name] or Moods[name] or Jobs[name] or Gifts[name]
  return if type(act) == "table" and act.draw then act else nil
end
Brain.find = find

function Brain.new()
  local brain = {}
  local scene = { act = Acts.stand, since = 0, name = "stand" }
  local queue, deck, taps = {}, {}, {}
  -- When it started to rest and how long it means to, in frames at a medium pace.
  local restSince, restSpan = 0, FPS * 2
  local mood, wanted, wantedSince = nil, nil, 0
  local napUntil = nil
  local trick = 0
  -- What it was asked to do, and the mood that was wanted at the time.
  local request = nil

  local function start(act, name, f, ctx)
    local needsFlip = ctx ~= nil and act.room > ctx.right and ctx.left > ctx.right
    scene = { act = act, since = f, name = name, isFlipped = needsFlip }
  end

  local function rest(f)
    scene = { act = Acts.stand, since = f, name = "stand" }
    request = nil
    restSince, restSpan = f, FPS * (REST_MIN + math.random() * (REST_MAX - REST_MIN))
  end

  -- Plays these acts one after another. Names or act tables.
  function brain.play(list, f, ctx)
    queue = table.clone(list)
    mood, napUntil = nil, nil
    local first = table.remove(queue, 1)
    if first then
      local act = if type(first) == "string" then find(first) else first
      start(act, if type(first) == "string" then first else "landing", f, ctx)
      request = { mood = wanted }
    end
  end

  local function deal(ctx)
    if #deck == 0 then
      deck = table.clone(Acts.routineAt(ctx.hour))
      if ctx.isLate then
        table.insert(deck, "nap")
        table.insert(deck, "stretch")
      end
      for _, trip in Brain.TRIPS do
        table.insert(deck, trip)
      end
      if ctx.isWeak then
        table.insert(deck, "faint")
        table.insert(deck, "faint")
      end
      table.insert(deck, "nap")
      deck = shuffled(deck)
    end
    return table.remove(deck)
  end

  -- Whether it is still going through what it was asked to do.
  local function isBusy(f)
    return request ~= nil and scene.act ~= Acts.stand and (#queue > 0 or f - scene.since < scene.act.frames)
  end

  -- Follows whatever the senses suggest, without flickering between moods.
  local function follow(f, ctx)
    local suggestion = if ctx.isQuiet then "sleep" else ctx.mood
    if suggestion ~= wanted then
      wanted, wantedSince = suggestion, f
    end
    -- A request goes before the mood it came in, but not before a new one.
    if wanted == mood or (isBusy(f) and request.mood == wanted) then
      return
    end
    local isSettled = f - wantedSince >= SETTLE and (mood == nil or f - scene.since >= HOLD)
    if not isSettled then
      return
    end
    local before = mood
    mood = wanted
    if mood ~= nil then
      queue, napUntil, request = {}, nil, nil
      return start(find(mood), mood, f, ctx)
    end
    -- It is over: close it properly.
    local outro = find(before).outro
    if before == "sleep" then
      brain.play({ "startle", "wave" }, f, ctx)
    elseif outro then
      brain.play({ outro }, f, ctx)
    else
      rest(f)
    end
  end

  -- The scene for frame `f`, and the trip it feels like taking, if any.
  function brain.at(f, ctx)
    follow(f, ctx)
    if mood ~= nil then
      return scene
    end
    if napUntil ~= nil then
      if f < napUntil then
        return scene
      end
      brain.play({ "stretch" }, f, ctx)
    elseif scene.act ~= Acts.stand and f - scene.since >= scene.act.frames then
      if #queue > 0 then
        brain.play(queue, f, ctx)
      else
        rest(f)
      end
    end
    local isRested = f - restSince >= restSpan * (PACES[ctx.pace] or 1)
    if scene.act == Acts.stand and wanted == nil and isRested then
      local pick = deal(ctx)
      if pick == "nap" then
        start(Moods.sleep, "sleep", f, ctx)
        napUntil = f + NAP
      elseif find(pick) then
        start(find(pick), pick, f, ctx)
      else
        rest(f)
        return scene, pick
      end
    end
    return scene
  end

  -- Somebody poked it.
  function brain.tap(f, ctx)
    local isAsleep = scene.act == Moods.sleep
    local recent = { f }
    for _, t in taps do
      if f - t < DIZZY_WINDOW then
        table.insert(recent, t)
      end
    end
    taps = recent
    if #taps >= DIZZY_TAPS then
      taps = {}
      return brain.play({ "dizzy" }, f, ctx)
    end
    if isAsleep then
      return brain.play({ "startle" }, f, ctx)
    end
    local tricks = Acts.tricksAt(ctx.hour)
    trick = trick % #tricks + 1
    brain.play({ tricks[trick] }, f, ctx)
  end

  -- Back on its feet after a trip, with these acts to go through first.
  function brain.arrive(f, list, ctx)
    if #list > 0 then
      brain.play(list, f, ctx)
    else
      queue, mood, napUntil = {}, nil, nil
      rest(f)
    end
  end

  function brain.scene()
    return scene
  end

  -- What it is in the middle of, for another brain to go on with.
  function brain.memory(f)
    return {
      name = scene.name,
      age = f - scene.since,
      isFlipped = scene.isFlipped,
      mood = mood,
      wanted = wanted,
      isRequest = request ~= nil,
      nap = if napUntil then napUntil - f else nil,
    }
  end

  -- Goes on with what another one was doing, as if frame `f` was the next one.
  function brain.resume(memory, f)
    local act = find(memory.name)
    if act == nil then
      return
    end
    scene = { act = act, since = f - memory.age, name = memory.name, isFlipped = memory.isFlipped }
    mood, wanted, wantedSince = memory.mood, memory.wanted, f
    request = if memory.isRequest then { mood = memory.wanted } else nil
    napUntil = if memory.nap then f + memory.nap else nil
  end

  return brain
end

return Brain
