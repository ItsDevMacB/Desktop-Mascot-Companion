--!nonstrict
-- What Claude Code is up to, from the little status file it keeps for every running session
-- (~/.claude/sessions/<pid>.json). Of each one only the process it belongs to and its status
-- count; what the session is about is none of a pet's business.

local Sessions = {}

local STATES = {
  busy = "working",
  waiting = "waiting",
  idle = "idle",
  -- It is done, and something it started is still running.
  shell = "idle",
}
-- Work shorter than this is not worth a celebration, in milliseconds.
local WORTH_IT = 10000

-- "working", "waiting", "idle", or nil when the file says something else.
function Sessions.stateOf(session)
  if type(session) ~= "table" or type(session.status) ~= "string" then
    return nil
  end
  return STATES[session.status]
end

-- Process numbers get reused: it is the same one if it started at the same time. `stat` is the text
-- of /proc/<pid>/stat, whose second field is a name with anything in it, in parentheses.
function Sessions.isSameProcess(session, stat)
  if type(stat) ~= "string" then
    return false
  end
  if session.procStart == nil then
    return true
  end
  local fields = {}
  for field in (stat:match("^.*%)%s+(.*)$") or ""):gmatch("%S+") do
    table.insert(fields, field)
  end
  -- Field 22, counting from the state, which is the third.
  return fields[20] == tostring(session.procStart)
end

-- Sums up all the sessions and says when something changes. `memory` is what another watcher left
-- behind, to carry on from there.
function Sessions.newWatcher(memory)
  local watcher = {}
  local current, since, count = "idle", 0, 0
  if type(memory) == "table" then
    current, since, count = memory.state or "idle", memory.since or 0, memory.count or 0
  end

  function watcher.memory()
    return { state = current, since = since, count = count }
  end

  -- Takes the state of every live session. Returns { state, seconds } if there is news, or nil.
  function watcher.look(states, now)
    local has = {}
    for _, state in states do
      has[state] = true
    end
    local state = if has.waiting then "waiting" elseif has.working then "working" else "idle"
    local wasClosed = #states < count
    count = #states
    if state == current then
      return nil
    end
    local before = current
    current = state
    if state ~= "idle" then
      -- Stopping to ask is part of the same job.
      since = if before == "idle" then now else since
      return { state = state }
    end
    if wasClosed or now - since < WORTH_IT then
      return { state = "idle" }
    end
    return { state = "done", seconds = math.floor((now - since) / 1000 + 0.5) }
  end

  return watcher
end

return Sessions
