-- Najlepsza droga na drzewku: na co wydać punkty, żeby DPS wybranej umiejętności wzrósł najbardziej.
-- Wszystkich kombinacji jest za dużo, więc szukamy porcjami: najpierw wpływ pojedynczych węzłów,
-- potem dla każdej liczby punktów zostaje kilka najlepszych dróg i te są rozwijane dalej.
-- H: funkcje z bridge.lua (calculator, brief, clean, take, refresh).
local json = require("dkjson")
return function(P, H)
	local job
	local function byId(a, b) return a.id < b.id end

	local function search(o)
		local spec = build.spec
		local f, base = H.calculator()
		base = H.brief(base)
		local count, cache = 0, {}

		-- Wynik dla zestawu zmian. Po każdym liczeniu oddajemy sterowanie, żeby okno mogło odpowiadać.
		local function eval(add, del, key)
			if key and cache[key] then return cache[key] end
			local ok, out = pcall(f, { addNodes = add, removeNodes = del }, false, nil, not o.keep)
			local r = ok and H.brief(out) or { dps = -1, life = 0, es = 0, ehp = 0 }
			r.fine = not o.keep or r.life >= base.life * 0.995 and r.es >= base.es * 0.995 and r.ehp >= base.ehp * 0.995
			if key then cache[key] = r end
			count = count + 1
			job.done = job.done + 1
			coroutine.yield()
			return r
		end
		local function stage(name, total) job.stage, job.done, job.total = name, 0, total end
		local function keyOf(set)
			local ids = {}
			for n in pairs(set) do ids[#ids + 1] = n.id end
			table.sort(ids)
			return table.concat(ids, ",")
		end

		-- Węzły, które wolno dobrać: zwykłe drzewko, bez ascendencji i węzłów zależnych od innych warunków.
		local free = {}
		local function allowed(n)
			local v = free[n]
			if v == nil then
				v = not n.ascendancyName and n.type ~= "ClassStart" and n.type ~= "AscendClassStart" and n.type ~= "Mastery" and n.type ~= "OnlyImage"
					and not n.isOnlyWeaponSet and not n.isMultipleChoiceOption and not n.unlockConstraint
					and not (n.variantRequirement and (not n.variantRequirement.effectId or not spec:IsNodeVariantVisible(n)))
					and (o.keystones or n.type ~= "Keystone")
				free[n] = v and true or false
			end
			return free[n]
		end
		-- Punkty zaczepienia: węzły brane zwykłymi punktami (nie z zestawu broni).
		local function roots(del)
			local r = {}
			for _, n in pairs(spec.allocNodes) do
				if not n.ascendancyName and n.type ~= "AscendClassStart" and (n.allocMode or 0) == 0 and not del[n] and #(n.intuitiveLeapLikesAffecting or {}) == 0 then r[#r + 1] = n end
			end
			table.sort(r, byId)
			return r
		end
		local function taken(n, add, del) return add[n] or n.alloc and not del[n] end

		-- Najkrótsze drogi z obecnych węzłów. Z równie krótkich wygrywa ta, po drodze której jest więcej DPS.
		local function reach(start, add, del, limit, value, only)
			local dist, sum, prev, layer, all = {}, {}, {}, {}, {}
			for _, n in ipairs(start) do dist[n] = 0; sum[n] = 0; layer[#layer + 1] = n end
			for n in pairs(add) do if not dist[n] then dist[n] = 0; sum[n] = 0; layer[#layer + 1] = n end end
			table.sort(layer, byId)
			for d = 1, limit do
				local nxt = {}
				for _, n in ipairs(layer) do
					for _, x in ipairs(n.linked) do
						if (only and only[x] or not only and allowed(x)) and not taken(x, add, del) and (not dist[x] or dist[x] == d) then
							local s = sum[n] + (value[x] or 0)
							if not dist[x] then nxt[#nxt + 1] = x; all[#all + 1] = x end
							if not dist[x] or s > sum[x] then dist[x] = d; sum[x] = s; prev[x] = n end
						end
					end
				end
				if #nxt == 0 then break end
				table.sort(nxt, byId)
				layer = nxt
			end
			return all, dist, sum, prev
		end
		local function pathTo(n, dist, prev)
			local p = {}
			while n and dist[n] > 0 do table.insert(p, 1, n); n = prev[n] end
			return p
		end
		local function extend(set, list)
			local s = {}
			for n in pairs(set) do s[n] = true end
			for _, n in ipairs(list) do s[n] = true end
			return s
		end

		-- Ile daje sam węzeł dołożony do zestawu. Węzły o tych samych modach liczymy raz.
		local function values(add, del, limit)
			local all = reach(roots(del), {}, del, limit, {})
			local reps, seen, value = {}, {}, {}
			for _, n in ipairs(all) do
				if not n.isAttribute and (n.modKey or "") ~= "" and not seen[n.modKey] then seen[n.modKey] = n; reps[#reps + 1] = n end
			end
			stage("Sprawdzam węzły w zasięgu", #reps)
			local ak, dk = keyOf(add), "|" .. keyOf(del)
			local at = eval(add, del, ak .. dk).dps
			local gain = {}
			for _, n in ipairs(reps) do gain[n.modKey] = add[n] and 0 or eval(extend(add, { n }), del, "m" .. n.modKey .. "+" .. ak .. dk).dps - at end
			-- Moda, którego wzorzec już jest w zestawie, sprawdzamy na innym węźle z tym samym modem.
			for _, n in ipairs(all) do
				if not n.isAttribute and add[seen[n.modKey or ""]] and not add[n] then
					gain[n.modKey] = eval(extend(add, { n }), del, "m" .. n.modKey .. "+" .. ak .. dk).dps - at
					seen[n.modKey] = n
				end
			end
			for _, n in ipairs(all) do value[n] = not n.isAttribute and gain[n.modKey] or 0 end
			-- Część Notable działa dopiero razem z dojściem (np. mody „z zaklęciami, które kosztują życie”).
			-- Nadwyżkę całej drogi ponad sumę jej węzłów dopisujemy do Notable.
			local near, dist, sum, prev = reach(roots(del), {}, del, limit, value)
			local big = {}
			for _, n in ipairs(near) do if (n.type == "Notable" or n.type == "Keystone") and dist[n] > 1 and not add[n] then big[#big + 1] = n end end
			stage("Sprawdzam Notable z dojściem", #big)
			local extra = {}
			for _, n in ipairs(big) do
				local list, known = pathTo(n, dist, prev), 0
				for _, x in ipairs(list) do if not add[x] then known = known + (value[x] or 0) end end
				local set = extend(add, list)
				extra[n] = eval(set, del, keyOf(set) .. dk).dps - at - known
			end
			for n, e in pairs(extra) do if e > at * 0.0005 then value[n] = value[n] + e end end
			return value
		end

		-- Rozwijanie dróg: best[k] to najlepsze znalezione zestawy za k punktów.
		local function grow(from, del, points, value, width, tries)
			local start, dk = roots(del), "|" .. keyOf(del)
			local best, top = {}, from
			for k = 0, points do best[k] = {} end
			best[from.n] = { from }
			for k = from.n, points - 1 do
				table.sort(best[k], function(a, b) return a.dps > b.dps end)
				for w = 1, math.min(width, #best[k]) do
					local st = best[k][w]
					local all, dist, sum, prev = reach(start, st.add, del, points - k, value)
					local goals = {}
					for _, n in ipairs(all) do if (value[n] or 0) > 0 then goals[#goals + 1] = n end end
					local picked, order = {}, {}
					local function pick(cmp, m)
						table.sort(goals, function(a, b) local x, y = cmp(a), cmp(b); if x ~= y then return x > y end return a.id < b.id end)
						for i = 1, math.min(m, #goals) do if not picked[goals[i]] then picked[goals[i]] = true; order[#order + 1] = goals[i] end end
					end
					pick(function(n) return sum[n] / dist[n] end, tries)
					pick(function(n) return sum[n] end, math.ceil(tries / 3))
					for _, n in ipairs(order) do
						local list = pathTo(n, dist, prev)
						local add = extend(st.add, list)
						local key = keyOf(add)
						local into = best[k + #list]
						if not into[key] then
							into[key] = true
							local r = eval(add, del, key .. dk)
							if r.fine and r.dps > st.dps then
								local s = { add = add, n = k + #list, dps = r.dps }
								into[#into + 1] = s
								if s.dps > top.dps then top = s end
							end
						end
					end
				end
			end
			return top
		end

		-- Węzły z zestawu, które można oddać bez odcinania pozostałych.
		local function connected(start, add, skip)
			local seen, q, i = {}, {}, 1
			for _, n in ipairs(start) do if n ~= skip then seen[n] = true; q[#q + 1] = n end end
			while q[i] do
				for _, x in ipairs(q[i].linked) do if add[x] and x ~= skip and not seen[x] then seen[x] = true; q[#q + 1] = x end end
				i = i + 1
			end
			for n in pairs(add) do if n ~= skip and not seen[n] then return false end end
			return true
		end
		-- Poprawki: oddajemy najsłabsze z dobranych węzłów i wydajemy te punkty jeszcze raz.
		local function polish(top, del, points, value)
			local start, dk = roots(del), "|" .. keyOf(del)
			for _ = 1, 3 do
				local cur, better = top, nil
				for _ = 1, math.min(4, top.n) do
					local worst
					local nodes = {}
					for n in pairs(cur.add) do nodes[#nodes + 1] = n end
					table.sort(nodes, byId)
					for _, n in ipairs(nodes) do
						if connected(start, cur.add, n) then
							local add = extend(cur.add, {})
							add[n] = nil
							local r = eval(add, del, keyOf(add) .. dk)
							if r.fine and (not worst or r.dps > worst.dps) then worst = { add = add, n = cur.n - 1, dps = r.dps } end
						end
					end
					if not worst then break end
					cur = worst
					local again = grow(cur, del, points, value, 1, 6)
					if again.dps > (better or top).dps * 1.00001 then better = again end
				end
				if not better then break end
				top = better
			end
			return top
		end

		-- Najsłabsze z obecnych węzłów, od końców gałęzi.
		local function weakest(limit)
			local del, order = {}, {}
			local function reached(skip)
				local seen, q, i, c = {}, {}, 1, 0
				for _, n in pairs(spec.allocNodes) do if n.type == "ClassStart" then seen[n] = true; q[#q + 1] = n end end
				while q[i] do
					for _, x in ipairs(q[i].linked) do if x.alloc and not del[x] and x ~= skip and not seen[x] then seen[x] = true; q[#q + 1] = x; c = c + 1 end end
					i = i + 1
				end
				return c
			end
			stage("Szukam słabych węzłów", limit * 12)
			for _ = 1, limit do
				local all, worst, pick = reached(), nil, nil
				for _, n in ipairs(roots(del)) do
					if n.type ~= "ClassStart" and n.type ~= "Socket" and not n.containJewelSocket and not n.isFreeAllocate and (o.keystones or n.type ~= "Keystone") and reached(n) == all - 1 then
						local d = extend(del, { n })
						local r = eval({}, d, "|" .. keyOf(d))
						if r.fine and (not worst or r.dps > worst.dps) then worst, pick = r, n end
					end
				end
				if not pick then break end
				del[pick] = true
				order[#order + 1] = pick
			end
			return del, order
		end

		local width = o.width or o.points + o.refund <= 15 and 6 or 4
		local function solve(del, points)
			local none = { add = {}, n = 0, dps = eval({}, del, "|" .. keyOf(del)).dps }
			local top = none
			-- Drugi raz liczymy węzły przy znalezionej drodze: część modów działa dopiero razem z innymi.
			for _ = 1, 2 do
				local value = values(top.add, del, points)
				stage("Układam drogę", points * width * 8)
				local new = grow(none, del, points, value, width, 12)
				if new.dps < top.dps then new = top end
				stage("Poprawiam drogę", 100)
				new = polish(new, del, points, value)
				if new.dps <= top.dps * 1.00001 then break end
				top = new
			end
			return top
		end
		local del, order = {}, {}
		local top = o.points > 0 and solve(del, o.points) or { add = {}, n = 0, dps = base.dps }
		if o.refund > 0 then
			local d, ord = weakest(o.refund)
			if #ord > 0 then
				local other = solve(d, o.points + #ord)
				if other.dps > top.dps * 1.0005 then
					-- Oddanego punktu, którego nie wydaliśmy, nie ma sensu oddawać.
					local left = math.min(o.points + #ord - other.n, #ord)
					while left > 0 do
						local n = table.remove(ord)
						if other.add[n] then other.add[n] = nil; other.n = other.n - 1; d[n] = nil
						else d[n] = nil; left = left - 1 end
					end
					top, del, order = other, d, ord
				end
			end
		end
		-- Oddane i wzięte z powrotem: to żadna zmiana.
		local gone = {}
		for _, n in ipairs(order) do if top.add[n] then top.add[n] = nil; del[n] = nil else gone[#gone + 1] = n end end

		-- Kolejność brania: najpierw to, co daje najwięcej na punkt.
		stage("Ustalam kolejność", 10)
		local steps, add, start = {}, {}, roots(del)
		local now = eval(add, del)
		local first = now
		local tail, lead -- ostatni węzeł poprzedniego kroku i jego Notable
		while true do
			local all, dist, _, prev = reach(start, add, del, 200, {}, top.add)
			if #all == 0 then break end
			local pick
			for _, n in ipairs(all) do
				local list = pathTo(n, dist, prev)
				local set = extend(add, list)
				local r = eval(set, del, keyOf(set) .. "|" .. keyOf(del))
				local g = (r.dps - now.dps) / #list
				if not pick or g > pick.g then pick = { list = list, r = r, g = g, node = n, from = prev[list[1]] } end
			end
			add = extend(add, pick.list)
			now = pick.r
			-- Dalszy ciąg tej samej gałęzi dopisujemy do poprzedniego kroku.
			local n, step = pick.node, steps[#steps]
			local big = n.type == "Notable" or n.type == "Keystone"
			if not (step and pick.from == tail and not (lead and big)) then
				step = { ids = {} }
				steps[#steps + 1] = step
				lead = nil
			end
			for _, x in ipairs(pick.list) do
				step.ids[#step.ids + 1] = x.id
				if x.type == "Notable" or x.type == "Keystone" then lead = x end
			end
			step.id, step.name, step.after = (lead or n).id, H.clean((lead or n).dn), now
			tail = n
		end
		local last = H.brief(f({ addNodes = add, removeNodes = del }))
		local removed = {}
		for _, n in ipairs(gone) do removed[#removed + 1] = { id = n.id, name = H.clean(n.dn) } end
		return { base = base, start = first, last = last, steps = steps, removed = removed, count = count }
	end

	function P.route_start(points, refund, keystones, keep, width)
		local _, base = H.calculator()
		if H.brief(base).dps <= 0 then error("Wybrana umiejętność ma 0 DPS, więc nie ma czego porównywać. Wybierz inną umiejętność.", 0) end
		job = { stage = "Zaczynam", done = 0, total = 1 }
		job.co = coroutine.create(search)
		job.o = { points = points, refund = refund, keystones = keystones, keep = keep, width = width }
		return "{}"
	end
	function P.route_step(seconds)
		local t = os.clock()
		repeat
			local ok, r = coroutine.resume(job.co, job.o)
			if not ok then job = nil; error(r, 0) end
			if coroutine.status(job.co) == "dead" then job = nil; return json.encode({ stage = "", done = 1, total = 1, plan = r }) end
		until os.clock() - t > seconds
		return json.encode({ stage = job.stage, done = job.done, total = math.max(job.total, job.done) })
	end
	-- Oddajemy od końców gałęzi, a potem bierzemy po jednym węźle w podanej kolejności.
	function P.route_apply(removed, added)
		local spec = build.spec
		local mode = spec.allocMode
		spec.allocMode = 0
		for _, id in ipairs(removed) do local n = spec.nodes[id]; if n and n.alloc then spec:DeallocNode(n) end end
		for _, id in ipairs(added) do local n = spec.nodes[id]; if n and not n.alloc then H.take(n) end end
		spec.allocMode = mode
		spec:AddUndoState()
		H.refresh()
		return P.snapshot()
	end
end
