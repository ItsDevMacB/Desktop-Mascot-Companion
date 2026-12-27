--!nonstrict
-- A make-believe Noctalia, just enough of it to run the whole plugin without a screen: a clock that
-- moves when told, settings, shared state, files, layers and the trees the scripts render. Every
-- entry gets globals and modules of its own, like in the real one. run.sh puts the source of each
-- script in `loaders` before this.

local World = {}

local FRAME = 16

local function merged(a, b)
  local t = table.clone(a)
  for key, value in b do
    t[key] = value
  end
  return t
end

-- What the plugin saves its settings with: `{ key = value, key = "value" }`.
local function parseInlineTable(text)
  local values = {}
  for key, value in (text:match("^{(.*)}$") or error("not a table: " .. text)):gmatch('([%w_]+) = ("?[^,"]*"?)') do
    value = value:match("^(.-)%s*$")
    if value == "true" or value == "false" then
      values[key] = value == "true"
    else
      values[key] = tonumber(value) or value:match('^"(.*)"$') or error("not a value: " .. value)
    end
  end
  return values
end

-- Enough of JSON for what the plugin does with it: scalars are written out, tables are kept aside.
local function newJson()
  local kept = {}
  return {
    encode = function(value)
      if type(value) == "string" then
        return '"' .. value .. '"'
      elseif type(value) ~= "table" then
        return tostring(value)
      end
      table.insert(kept, table.clone(value))
      return "table:" .. #kept
    end,
    decode = function(text)
      local n = tonumber(text:match("^table:(%d+)$"))
      return if n then table.clone(kept[n]) else nil
    end,
  }
end

local function newUi()
  local ui = {}
  for _, kind in { "column", "row", "box", "label", "glyph", "button", "toggle", "pixelStream" } do
    ui[kind] = function(props, children)
      return { type = kind, props = props or {}, children = children or {} }
    end
  end
  return ui
end

-- Noctalia drops, with a warning, the children a node has beyond these.
local MAX_CHILDREN = 256

local function checkSizes(node)
  assert(#node.children <= MAX_CHILDREN, `{#node.children} children in one {node.type}`)
  for _, child in node.children do
    checkSizes(child)
  end
end

function World.new(settings)
  local world = {
    now = 1000000,
    config = settings,
    state = {},
    files = {},
    layers = { pet = { isShown = false }, grip = { isShown = false } },
    logs = {},
    trees = {},
    notices = {},
    outputs = { { name = "A", width = 1920, height = 1080, scale = 1, scaleFactor = 1, focused = true } },
    media = nil,
    cpu = 5,
    entries = {},
    -- How many times the settings have been sent to be saved, and what comes of it: nothing when the
    -- configuration is read-only, or when it says yes and forgets.
    saves = 0,
    -- The command of the companion that is running.
    companion = nil,
    isReadOnly = false,
    isForgetful = false,
    isPanelOpen = false,
    lacksPython = false,
    -- Where the plugin is, what the settings say of the plugins, and the version of its code.
    dir = "/plugin",
    plugins = nil,
    version = nil,
    -- What there is at the only address it asks: { ok, status, body }. Nothing without a connection.
    answer = { ok = false, status = 0, body = "" },
    visits = 0,
    -- Noctalia is 5.6.0 or newer: its notices have buttons.
    hasButtons = true,
    -- The updates it has asked for, by the name of the source, and what the command says of them.
    updates = {},
    updateExit = 0,
    json = newJson(),
    onLayerMoved = nil,
    onRender = nil,
  }
  local watchers, deliveries = {}, {}
  local ui = newUi()

  -- ── What the scripts see ───────────────────────────────────────────────────

  local function apiFor(entry)
    local noctalia = {
      nowMs = function() return world.now end,
      getConfig = function(key) return world.config[key] end,
      getSetting = function(key) return if key == "plugins" then world.plugins else nil end,
      getColor = function(role) return if role == "primary" then "#336699" else nil end,
      outputs = function() return world.outputs end,
      focusedOutputName = function() return world.outputs[1].name end,
      getenv = function(name) return ({ HOME = "/home/me", XDG_RUNTIME_DIR = "/run/me", WAYLAND_DISPLAY = "wayland-1" })[name] end,
      pluginDir = function() return world.dir end,
      pluginDataDir = function() return "/data" end,
      commandExists = function(name) return name ~= "python3" or not world.lacksPython end,
      readFile = function(path) return world.files[path] end,
      writeFile = function(path, text) world.files[path] = text end,
      removeFile = function(path) world.files[path] = nil end,
      listDir = function(path)
        local names = {}
        for file in world.files do
          local name = file:match("^(.*)/[^/]+$") == path and file:match("[^/]+$")
          if name then
            table.insert(names, name)
          end
        end
        return names
      end,
      json = world.json,
      log = function(text) table.insert(world.logs, text) end,
      tr = function(key, args)
        local value = args and (args.count or args.version)
        return if value then `{key}:{value}` else key
      end,
      openPath = if world.hasButtons then function() end else nil,
      notify = function(title, body, options)
        table.insert(world.notices, title)
        world.notice = { title = title, body = body, options = options }
      end,
      http = function(request, done)
        assert(request.url:match("^https://raw%.githubusercontent%.com/ItsDevMacB/"), "an unknown address: " .. request.url)
        assert(request.follow_redirects, "it would not go where it is sent")
        world.visits += 1
        table.insert(deliveries, function() done(world.answer) end)
        return true
      end,
      mediaPlayer = function() return world.media end,
      systemStats = function() return { cpu = { usagePercent = world.cpu } } end,
      notifyError = function(_, text) table.insert(world.notices, text) end,
      setUpdateInterval = function(ms)
        assert(entry.name ~= "panel", "panels ignore the update interval")
        entry.interval = ms
      end,
      -- The settings window shows what there was in the configuration when it opened.
      openSettings = function() world.settingsShown = world.config end,
      togglePanel = function()
        table.insert(deliveries, if world.isPanelOpen then world.closePanel else world.openPanel)
      end,
      openColorPicker = function(_, onPick) onPick("#123456") end,
      runStream = function(command, onLine)
        world.companion, entry.onLine = command, onLine
        return true
      end,
      idle = {
        watch = function(seconds, fn)
          world.idleAfter, world.setAway = seconds, fn
          return 1
        end,
        unwatch = function() return true end,
      },
      -- The only commands it runs: the one that updates the plugin and the one that saves the settings.
      runAsync = function(argv, done)
        if argv[3] == "plugins" then
          assert(#argv == 5 and table.concat(argv, " ", 1, 4) == "noctalia msg plugins update", "an unknown command")
          table.insert(world.updates, argv[5])
          table.insert(deliveries, function() done({ exitCode = world.updateExit, stdout = "", stderr = "" }) end)
          return true
        end
        assert(#argv == 5 and table.concat(argv, " ", 1, 3) == "noctalia msg config-set", "an unknown command")
        assert(argv[4] == 'plugin_settings."itsdevmacb/desk-buddy"', "not its settings: " .. argv[4])
        local changes = parseInlineTable(argv[5])
        world.saves += 1
        table.insert(deliveries, function()
          if world.isReadOnly or world.isForgetful then
            done({ exitCode = if world.isReadOnly then 1 else 0, stdout = "", stderr = "" })
          else
            world.set(changes)
          end
        end)
        return true
      end,
      state = {
        get = function(key) return world.state[key] end,
        set = function(key, value) world.tell(key, value) end,
        watch = function(key, fn) table.insert(watchers, { key = key, fn = fn, entry = entry }) end,
      },
      layer = {
        configure = function(id, options)
          world.layers[id] = merged(world.layers[id], options)
          if options.margins and world.onLayerMoved then
            world.onLayerMoved(id, options.margins)
          end
        end,
        -- The script of a layer runs for as long as the layer is on the screen.
        show = function(id)
          table.insert(deliveries, function()
            world.layers[id] = merged(world.layers[id], { isShown = true })
            if not world.entries[id] then
              world.start(id)
            end
          end)
        end,
        hide = function(id)
          table.insert(deliveries, function()
            world.layers[id] = merged(world.layers[id], { isShown = false })
            if world.entries[id] then
              world.stop(id)
            end
          end)
        end,
      },
    }
    local function render(tree)
      checkSizes(tree)
      world.trees[entry.name] = tree
      if world.onRender then
        world.onRender(entry.name, tree)
      end
    end
    return {
      noctalia = noctalia,
      ui = ui,
      layer = {
        outputName = function() return world.outputs[1].name end,
        render = render,
        setNeedsFrameTick = function(isWanted) entry.wantsFrames = isWanted end,
      },
      -- A panel has no clock of its own: it lives off the frames of the display while it is open.
      panel = {
        render = render,
        setNeedsFrameTick = function(isWanted) entry.wantsFrames = isWanted end,
        close = function() table.insert(deliveries, world.closePanel) end,
      },
      barWidget = { render = render, setTooltip = function() end, outputName = function() return "A" end },
    }
  end

  -- ── Running them ───────────────────────────────────────────────────────────

  function world.start(name)
    local entry = { name = name, interval = 1000, due = world.now }
    local env = setmetatable(apiFor(entry), { __index = getfenv(0) })
    local cache = {}
    env.require = function(path)
      local module = path:match("([%w_]+)%.luau$")
      if module == "version" and world.version then
        return world.version
      end
      if cache[module] == nil then
        cache[module] = setfenv(loaders[module], env)()
      end
      return cache[module]
    end
    entry.env = env
    world.entries[name] = entry
    setfenv(loaders[name], env)()
    return entry
  end

  function world.stop(name)
    local entry = world.entries[name]
    if rawget(entry.env, "onExit") then
      entry.env.onExit()
    end
    world.entries[name] = nil
    for i = #watchers, 1, -1 do
      if watchers[i].entry == entry then
        table.remove(watchers, i)
      end
    end
  end

  function world.call(name, hook, ...)
    return world.entries[name].env[hook](...)
  end

  -- Changes something in the shared state. Whoever watches it hears about it a moment later.
  function world.tell(key, value)
    world.state[key] = value
    table.insert(deliveries, function()
      for _, it in table.clone(watchers) do
        if it.key == key then
          it.fn(value)
        end
      end
    end)
  end

  function world.openPanel()
    world.isPanelOpen = true
    world.call("panel", "onOpen")
  end

  function world.closePanel()
    if world.isPanelOpen then
      world.isPanelOpen = false
      world.call("panel", "onClose")
    end
  end

  -- Changes some settings. Everything is built anew: that closes the panel, and takes the layers off
  -- the screen until somebody shows them again.
  function world.set(changes)
    world.closePanel()
    world.config = merged(world.config, changes)
    for _, name in { "pet", "grip" } do
      world.layers[name] = { isShown = false }
      if world.entries[name] then
        world.stop(name)
      end
    end
    for _, name in { "panel", "widget", "service" } do
      world.stop(name)
      world.start(name)
    end
  end

  -- Noctalia has brought another version of the plugin: everything starts again with its code.
  function world.become(version)
    world.version = version
    world.set({ release = version })
  end

  local function deliver()
    local batch = deliveries
    deliveries = {}
    for _, fn in batch do
      fn()
    end
  end

  -- How long until something can happen: a frame of the display, or longer when nothing moves.
  local function untilNext(over)
    if #deliveries > 0 then
      return FRAME
    end
    local due = over
    for _, entry in world.entries do
      if entry.wantsFrames then
        return FRAME
      elseif rawget(entry.env, "update") then
        due = math.min(due, entry.due)
      end
    end
    return math.max(FRAME, due - world.now)
  end

  -- Lets time go by. Stops, and says so, as soon as `isEnough` does; it is asked at every step.
  function world.wait(seconds, isEnough)
    local over = world.now + seconds * 1000
    while world.now < over do
      world.now += untilNext(over)
      deliver()
      for name, entry in table.clone(world.entries) do
        if entry.wantsFrames then
          entry.env.onFrameTick(string.format("%.3f", FRAME))
        end
        if world.entries[name] == entry and world.now >= entry.due and rawget(entry.env, "update") and name ~= "panel" then
          entry.due = world.now + entry.interval
          entry.env.update()
        end
      end
      if isEnough and isEnough() then
        return true
      end
    end
    return false
  end

  function world.doing()
    return world.state.doing
  end

  -- Every node of the last tree an entry rendered.
  function world.nodes(name)
    local list = {}
    local function visit(node)
      table.insert(list, node)
      for _, child in node.children do
        visit(child)
      end
    end
    visit(world.trees[name])
    return list
  end

  function world.find(name, key)
    for _, node in world.nodes(name) do
      if node.props.key == key then
        return node
      end
    end
    return nil
  end

  return world
end
