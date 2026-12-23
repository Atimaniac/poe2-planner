-- Most między plannerem a silnikiem Path of Building 2 (uruchamianym bez okna).
local json = require("dkjson")
P = {}

local STATS = { "TotalDPS", "CombinedDPS", "FullDPS", "TotalDotDPS", "AverageDamage", "AverageHit", "Speed", "CritChance", "CritMultiplier",
	"HitChance", "Life", "EnergyShield", "Mana", "Spirit", "Armour", "Evasion", "FireResist", "ColdResist", "LightningResist", "ChaosResist",
	"TotalEHP", "MovementSpeedMod", "ManaCost", "Str", "Dex", "Int" }

local function num(v)
	if type(v) == "number" and v == v and v ~= math.huge and v ~= -math.huge then return v end
end
local function clean(s) return (StripEscapes(tostring(s or "")):gsub("%^x%x%x%x%x%x%x", "")) end

-- Jedna liczba do porównań: to samo, co PoB2 pokazuje jako łączny DPS umiejętności.
local function dpsOf(o)
	if not o then return 0 end
	local m = o.Minion
	local v = num(o.CombinedDPS) or num(o.TotalDPS) or 0
	if v == 0 and m then v = num(m.CombinedDPS) or num(m.TotalDPS) or 0 end
	if v == 0 then v = num(o.CombinedAvg) or num(o.AverageDamage) or 0 end
	return v
end
local function brief(o)
	return { dps = dpsOf(o), life = num(o.Life) or 0, es = num(o.EnergyShield) or 0, ehp = num(o.TotalEHP) or 0 }
end

local calcFunc, calcBase
local function refresh()
	build.buildFlag = true
	runCallback("OnFrame")
	calcFunc, calcBase = nil, nil
	if __mainObject__.promptMsg then
		local m = clean(__mainObject__.promptMsg)
		__mainObject__.promptMsg = nil
		error(m, 0)
	end
end
local function calculator()
	if not calcFunc then calcFunc, calcBase = build.calcsTab:GetMiscCalculator() end
	return calcFunc, calcBase
end

local function lines(item, key, kind, out)
	for i, m in ipairs(item[key] or {}) do
		if item:CheckModLineVariant(m) then
			local text = m.line
			if m.range and itemLib and itemLib.applyRange then
				local ok, t = pcall(itemLib.applyRange, m.line, m.range, m.valueScalar, m.corruptedRange)
				if ok and t then text = t end
			end
			out[#out + 1] = { text = clean(text), kind = kind, key = key, index = i, known = not m.extra }
		end
	end
end
local function describe(item)
	local mods = {}
	lines(item, "enchantModLines", "enchant", mods)
	lines(item, "runeModLines", "rune", mods)
	lines(item, "implicitModLines", "implicit", mods)
	lines(item, "explicitModLines", "explicit", mods)
	return { name = clean(item.title or item.name), base = clean(item.baseName), rarity = item.rarity or "NORMAL", kind = item.type or "", mods = mods }
end

-- Dymek przedmiotu układa PoB2: te same linie i kolory co w grze. Kody kolorów (^x, ^7) zamienia okno.
local function tip(item, slot)
	local tab = build.itemsTab
	local old = tab.showStatDifferences
	tab.showStatDifferences = false
	local tt = new("Tooltip"):Tooltip()
	local ok = pcall(tab.AddItemTooltip, tab, tt, item, slot)
	tab.showStatDifferences = old
	local out = {}
	for _, l in ipairs(ok and tt.lines or {}) do
		if not l.text then
			if #out > 0 and not out[#out].sep then out[#out + 1] = { sep = true } end
		elseif clean(l.text) ~= "" and not clean(l.text):match("^Tip:") then
			out[#out + 1] = { text = l.text }
		end
	end
	while #out > 0 and out[#out].sep do out[#out] = nil end
	return { header = item.rarity or "NORMAL", runic = item.runicItem and true or false, lines = out }
end

-- Miejsca widoczne w grze, także puste. pos: miejsce na postaci bez numeru zestawu broni.
local function allSlots()
	local out = {}
	for _, slot in ipairs(build.itemsTab.orderedSlots) do
		local ok
		if slot.nodeId then ok = build.spec.allocNodes[slot.nodeId] ~= nil
		else
			local good, v = pcall(function() if type(slot.shown) == "function" then return slot.shown() end return slot.shown end)
			ok = good and v
		end
		if ok and slot.weaponSet and slot.weaponSet ~= (build.itemsTab.activeItemSet.weaponSet or 1) then ok = false end
		if ok then out[#out + 1] = { slot = slot.slotName, pos = slot.weaponSet and not slot.parentSlot and baseWeaponSlotName(slot.slotName) or slot.slotName } end
	end
	return out
end

local function shownSlots()
	local out = {}
	for _, slot in ipairs(build.itemsTab.orderedSlots) do
		local ok = not slot.weaponSet or slot.weaponSet == (build.itemsTab.activeItemSet.weaponSet or 1)
		if ok and slot.selItemId and slot.selItemId ~= 0 and build.itemsTab.items[slot.selItemId] and (not slot.nodeId or build.spec.allocNodes[slot.nodeId]) then
			out[#out + 1] = slot
		end
	end
	return out
end

function P.snapshot()
	local out = build.calcsTab.mainOutput
	local spec = build.spec
	local r = { stats = {}, dps = dpsOf(out), skills = {}, items = {}, alloc = {}, class = spec.curClassName, ascendancy = (spec.curAscendClass or {}).internalId or spec.curAscendClassBaseName or "",
		ascendancy_name = spec.curAscendClassName or "", level = build.characterLevel, tree = spec.treeVersion, main = build.mainSocketGroup, engine = P.version,
		slots = allSlots(), weapon_set = build.itemsTab.activeItemSet.weaponSet or 1, weapon_sets = build.itemsTab.GetWeaponSetCount and build.itemsTab:GetWeaponSetCount() or 2 }
	for _, k in ipairs(STATS) do r.stats[k] = num(out[k]) end
	for i, g in ipairs(build.skillsTab.socketGroupList) do
		local gems = {}
		for _, gem in ipairs(g.gemList) do
			local n = clean(gem.nameSpec)
			if n ~= "" then gems[#gems + 1] = { name = n, level = gem.level or 1, quality = gem.quality or 0, enabled = gem.enabled and true or false,
				support = gem.gemData and gem.gemData.grantedEffect and gem.gemData.grantedEffect.support and true or false } end
		end
		r.skills[#r.skills + 1] = { index = i, name = clean(g.displayLabel or g.label or ("#" .. i)), enabled = g.enabled and true or false, gems = gems }
	end
	for _, slot in ipairs(shownSlots()) do
		local item = build.itemsTab.items[slot.selItemId]
		local d = describe(item)
		d.tip = tip(item, slot)
		d.slot = slot.slotName
		d.label = clean(slot.label or slot.slotName)
		r.items[#r.items + 1] = d
	end
	for id in pairs(spec.allocNodes) do r.alloc[#r.alloc + 1] = id end
	local used, asc = spec:CountAllocNodes()
	r.points, r.asc_points = used or 0, asc or 0
	return json.encode(r)
end

function P.load(xml)
	wipeGlobalCache()
	loadBuildFromXML(xml, "Import")
	if __mainObject__.promptMsg then local m = clean(__mainObject__.promptMsg); __mainObject__.promptMsg = nil; error(m, 0) end
	if __mainObject__.main.mode ~= "BUILD" then error("PoB2 nie wczytał tego buildu", 0) end
	refresh()
	return P.snapshot()
end
function P.save() return build:SaveDB("code") end

function P.skill(i)
	build.mainSocketGroup = i
	build.modFlag = true
	refresh()
	return P.snapshot()
end

function P.class(name, asc)
	local id = build.spec.tree.classNameMap[name]
	if not id then error("Brak klasy " .. tostring(name), 0) end
	if build.spec.curClassId ~= id then build.spec:SelectClass(id) end
	for k, a in pairs(build.spec.curClass.classes) do
		if a.id == asc or a.internalId == asc or a.name == asc then build.spec:SelectAscendClass(k) end
	end
	refresh()
	return P.snapshot()
end

-- Węzły "Attribute" w grze wymagają wyboru; bierzemy główny atrybut klasy.
local function take(n)
	local c = build.spec.curClass
	local int, dex, str = c.base_int or 0, c.base_dex or 0, c.base_str or 0
	local want = "Strength"
	if dex > str and dex >= int then want = "Dexterity" elseif int > str and int > dex then want = "Intelligence" end
	for _, x in ipairs(n.path or {}) do
		if x.isAttribute then build.spec.attributeIndex = build.spec:GetAttributeIndexForNodeId(x.id, want); break end
	end
	build.spec:AllocNode(n)
end
function P.take(ids)
	for _, id in ipairs(ids) do local n = build.spec.nodes[id]; if n and not n.alloc then take(n) end end
	refresh()
	return P.snapshot()
end

function P.toggle(id)
	local n = build.spec.nodes[id]
	if not n then error("Tego węzła nie ma w danych PoB2", 0) end
	if n.alloc then build.spec:DeallocNode(n) else take(n) end
	build.spec:AddUndoState()
	refresh()
	return P.snapshot()
end

-- Wpływ węzła: sam węzeł i cała droga do niego (albo wszystko, co odpadnie po usunięciu).
function P.node(id)
	local n = build.spec.nodes[id]
	if not n then return json.encode({ ok = false }) end
	local f, base = calculator()
	local set, count, one = {}, 0, nil
	for _, x in ipairs((n.alloc and n.depends) or n.path or {}) do set[x] = true; count = count + 1 end
	if count == 0 then return json.encode({ ok = false }) end
	local all
	if n.alloc then all = f({ removeNodes = set }) else all = f({ addNodes = set }) end
	all = brief(all)
	one = n.alloc and brief(f({ removeNodes = { [n] = true } })) or brief(f({ addNodes = { [n] = true } }))
	return json.encode({ ok = true, alloc = n.alloc and true or false, cost = count, base = brief(base), one = one, all = all })
end

-- Najlepsze notable w zasięgu, liczone porcjami, żeby okno nie czekało.
local queue
function P.near_start(limit)
	queue = {}
	for _, n in pairs(build.spec.nodes) do
		if n.type == "Notable" and not n.alloc and n.path and #n.path > 0 and #n.path <= limit and not n.ascendancyName and n.modKey ~= "" then queue[#queue + 1] = n end
	end
	table.sort(queue, function(a, b) return #a.path < #b.path end)
	return #queue
end
function P.near_step(count)
	local f, base = calculator()
	local b, out = dpsOf(base), {}
	for _ = 1, count do
		local n = table.remove(queue, 1)
		if not n then break end
		local set = {}
		for _, x in ipairs(n.path) do set[x] = true end
		out[#out + 1] = { id = n.id, name = clean(n.dn), cost = #n.path, dps = dpsOf(f({ addNodes = set }, false, nil, true)), base = b }
	end
	return json.encode({ left = #queue, found = out })
end

-- Wpływ każdego moda założonych przedmiotów: liczymy przedmiot bez tej jednej linii.
function P.mods(slotName)
	local f, base = calculator()
	local slot = build.itemsTab.slots[slotName]
	local item = slot and build.itemsTab.items[slot.selItemId]
	if not item then return json.encode({ slot = slotName, base = brief(base), mods = {} }) end
	local out = {}
	for i, m in ipairs(describe(item).mods) do
		local copy = new("Item"):Item(item:BuildRaw())
		if copy.base and copy[m.key] and copy[m.key][m.index] then
			table.remove(copy[m.key], m.index)
			copy:BuildAndParseRaw()
			local o = brief(f({ repSlotName = slotName, repItem = copy }))
			out[#out + 1] = { slot = slotName, index = i, text = m.text, kind = m.kind, dps = o.dps, life = o.life, es = o.es, ehp = o.ehp }
		end
	end
	return json.encode({ slot = slotName, base = brief(base), mods = out })
end

local function parse(raw)
	local item = new("Item"):Item(raw)
	if not item.base then error("To nie wygląda na przedmiot z PoE 2. Skopiuj go w grze skrótem Ctrl+C.", 0) end
	return item
end
function P.compare(raw)
	local item = parse(raw)
	local f, base = calculator()
	local out = {}
	for _, slot in ipairs(build.itemsTab.orderedSlots) do
		local set = build.itemsTab.activeItemSet.weaponSet or 1
		if (not slot.weaponSet or slot.weaponSet == set) and (not slot.nodeId or build.spec.allocNodes[slot.nodeId]) and build.itemsTab:IsItemValidForSlot(item, slot.slotName) then
			local o = brief(f({ repSlotName = slot.slotName, repItem = item }))
			o.slot = slot.slotName
			out[#out + 1] = o
		end
	end
	local d = describe(item)
	d.tip = tip(item)
	return json.encode({ item = d, base = brief(base), slots = out })
end
function P.equip(raw, slotName)
	local item = parse(raw)
	build.itemsTab:AddItem(item, true)
	build.itemsTab.slots[slotName]:SetSelItemId(item.id)
	build.itemsTab:PopulateSlots()
	refresh()
	return P.snapshot()
end
function P.unequip(slotName)
	local slot = build.itemsTab.slots[slotName]
	if not slot then error("Nie ma miejsca " .. tostring(slotName), 0) end
	slot:SetSelItemId(0)
	build.itemsTab:PopulateSlots()
	refresh()
	return P.snapshot()
end
function P.weapon_set(n)
	build.itemsTab.activeItemSet.weaponSet = n
	refresh()
	return P.snapshot()
end
function P.new(class, asc, level)
	newBuild()
	build.characterLevel = level
	build.characterLevelAutoMode = false
	return P.class(class, asc)
end
function P.gems(text)
	build.skillsTab:PasteSocketGroup(text)
	refresh()
	return P.snapshot()
end
P.version = tostring(__mainObject__.versionNumber)
-- Dla route.lua.
return { calculator = calculator, brief = brief, clean = clean, take = take, refresh = refresh }
