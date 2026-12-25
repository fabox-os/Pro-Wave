-- Run by REAPER for `cargo xtask reaper-bench`: builds the twin of the song in BENCH_DIR (one
-- track per source file; with BENCH_FX=1 an EQ, a compressor and a send to a reverb on each),
-- saves it with its render settings, saves an empty song too, and quits.
local dir = os.getenv("BENCH_DIR")
local tracks = tonumber(os.getenv("BENCH_TRACKS"))
local seconds = tonumber(os.getenv("BENCH_SECONDS"))
local fx = os.getenv("BENCH_FX") == "1"
local report = io.open(dir .. "/build.txt", "w")

local function fail(what)
  report:write("failed: " .. what .. "\n")
  report:close()
  reaper.Main_OnCommand(40004, 0)
end

local function add_fx(track, name)
  local at = reaper.TrackFX_AddByName(track, name, false, -1)
  if at < 0 then fail("no effect " .. name) end
  return at
end

local function new_track()
  local n = reaper.CountTracks(0)
  reaper.InsertTrackAtIndex(n, false)
  return reaper.GetTrack(0, n)
end

local function render_settings(name, length)
  reaper.GetSetProjectInfo(0, "RENDER_SETTINGS", 0, true)
  reaper.GetSetProjectInfo(0, "RENDER_BOUNDSFLAG", 0, true)
  reaper.GetSetProjectInfo(0, "RENDER_STARTPOS", 0, true)
  reaper.GetSetProjectInfo(0, "RENDER_ENDPOS", length, true)
  reaper.GetSetProjectInfo(0, "RENDER_TAILFLAG", 0, true)
  reaper.GetSetProjectInfo(0, "RENDER_SRATE", 48000, true)
  reaper.GetSetProjectInfo(0, "RENDER_CHANNELS", 2, true)
  reaper.GetSetProjectInfo(0, "RENDER_ADDTOPROJ", 0, true)
  reaper.GetSetProjectInfo(0, "PROJECT_SRATE", 48000, true)
  reaper.GetSetProjectInfo(0, "PROJECT_SRATE_USE", 1, true)
  reaper.GetSetProjectInfo_String(0, "RENDER_FILE", dir, true)
  reaper.GetSetProjectInfo_String(0, "RENDER_PATTERN", name, true)
  -- WAVE, 24 bits.
  reaper.GetSetProjectInfo_String(0, "RENDER_FORMAT", "ZXZhdxgAAA==", true)
end

render_settings("empty", 0.1)
reaper.Main_SaveProjectEx(0, dir .. "/empty.rpp", 0)

local reverb
if fx then
  reverb = new_track()
  add_fx(reverb, "ReaVerbate (Cockos)")
end
for i = 0, tracks - 1 do
  local track = new_track()
  local item = reaper.AddMediaItemToTrack(track)
  local take = reaper.AddTakeToMediaItem(item)
  local source = reaper.PCM_Source_CreateFromFile(string.format("%s/src%03d.wav", dir, i))
  if not source then fail("no source file " .. i) end
  reaper.SetMediaItemTake_Source(take, source)
  reaper.SetMediaItemInfo_Value(item, "D_POSITION", 0)
  reaper.SetMediaItemInfo_Value(item, "D_LENGTH", seconds)
  reaper.SetMediaItemInfo_Value(item, "D_FADEINLEN", 0)
  reaper.SetMediaItemInfo_Value(item, "D_FADEOUTLEN", 0)
  reaper.SetMediaItemInfo_Value(item, "D_FADEINLEN_AUTO", 0)
  reaper.SetMediaItemInfo_Value(item, "D_FADEOUTLEN_AUTO", 0)
  if fx then
    local eq = add_fx(track, "ReaEQ (Cockos)")
    -- Three active bands, as the Channel EQ's: low shelf, bell, high shelf.
    reaper.TrackFX_SetEQParam(track, eq, 1, 0, 1, 1.41, false)
    reaper.TrackFX_SetEQParam(track, eq, 2, 0, 1, 0.63, false)
    reaper.TrackFX_SetEQParam(track, eq, 4, 0, 1, 1.26, false)
    local comp = add_fx(track, "ReaComp (Cockos)")
    reaper.TrackFX_SetParam(track, comp, 0, 0.125) -- threshold: -18 dB
    reaper.TrackFX_SetParamNormalized(track, comp, 1, 0.02) -- a ratio of about 3:1
    local send = reaper.CreateTrackSend(track, reverb)
    reaper.SetTrackSendInfo_Value(track, 0, send, "D_VOL", 0.18)
  end
end
render_settings("reaper", seconds)
reaper.Main_SaveProjectEx(0, dir .. "/project.rpp", 0)

report:write(string.format("REAPER %s: %d tracks", reaper.GetAppVersion(), reaper.CountTracks(0)))
if fx then
  local track = reaper.GetTrack(0, 1)
  for at = 0, reaper.TrackFX_GetCount(track) - 1 do
    local _, name = reaper.TrackFX_GetFXName(track, at, "")
    report:write(", " .. name)
  end
  local _, threshold = reaper.TrackFX_GetFormattedParamValue(track, 1, 0, "")
  local _, ratio = reaper.TrackFX_GetFormattedParamValue(track, 1, 1, "")
  report:write(string.format(" (threshold %s dB, ratio %s), a send each to ReaVerbate", threshold, ratio))
end
report:write("\ndone\n")
report:close()
-- Opened again, the song counts as saved, so that quitting asks nothing.
reaper.Main_openProject("noprompt:" .. dir .. "/project.rpp")
reaper.Main_OnCommand(40004, 0)
