-- Rzeczy, które w oryginale daje program okienkowy PoB2.
local u = {}
for k, v in pairs(string) do u[k] = v end
function u.next(s, i, d) local n = (i or 0) + (d or 1); if n < 1 or n > #s + 1 then return nil end; return n end
package.preload["lua-utf8"] = function() return u end
arg = arg or {}
-- Skrypty PoB2 zaczynają się linią "#@", którą trzeba pominąć.
function loadfile(name)
	local f, err = io.open(name, "rb")
	if not f then return nil, err end
	local s = f:read("*a"); f:close()
	return loadstring((s:gsub("^\239\187\191", ""):gsub("^#[^\n]*", "")), "@" .. name)
end
function dofile(name)
	local f, err = loadfile(name)
	if not f and name:match("SimpleGraphic") then f, err = loadstring(__simplegraphic, "@" .. name) end
	if not f then error(err, 0) end
	local r = { f() }
	if name:match("SimpleGraphic") then
		Inflate = __inflate
		GetTime = __clock
		-- PoB2 nie może w tle zapisywać plików ani uruchamiać aktualizacji.
		LaunchSubScript = function() end
		OpenURL = function() end
		SpawnProcess = function() end
	end
	return unpack(r)
end
print = function() end
-- Tylko odczyt: planner nie może zmienić ustawień ani zapisanych buildów w PoB2.
local open = io.open
function io.open(name, mode)
	if mode and mode:match("[wa+]") then return nil, "tylko odczyt" end
	return open(name, mode)
end
os.remove = function() return nil, "tylko odczyt" end
os.rename = os.remove
os.execute = function() end
os.exit = function() end
