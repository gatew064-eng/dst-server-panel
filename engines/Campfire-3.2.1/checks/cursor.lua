-- SPDX-License-Identifier: MIT
-- A live item must be visited once in physical order even after nil runs.
local function visit(t)
    local sum, n = 0, 0
    for k,v in pairs(t) do
        assert(t[k] == v)
        sum = (sum * 131 + v) % 10000019
        n = n + 1
    end
    return sum, n
end
local function check(t)
    local sum, n, k = 0, 0, nil
    while true do
        k = next(t, k)
        if k == nil then break end
        sum = (sum * 131 + t[k]) % 10000019
        n = n + 1
    end
    for _=1,80 do
        local s, count = visit(t)
        assert(n == count and s == sum)
    end
end
for gap=1,13 do
    local a,b,c = {},{},{}
    for i=1,257 do
        a[i], b["field"..i], c[i], c["child"..i] = i, i, i, i+1
    end
    for i=1,257 do
        if i % gap ~= 0 then
            a[i], b["field"..i], c[i], c["child"..i] = nil,nil,nil,nil
        end
    end
    check(a) check(b) check(c)
end
local owner = {}
for i=1,1024 do owner[10000+i]={i} end
collectgarbage("collect")
for batch=1,60 do
    for i=1,512 do
        owner[10000+i] = {i,batch}
        if i%9 == 0 then owner[10000+i]=nil end
    end
    tick()
    for i=1,512 do
        local v=owner[10000+i]
        if i%9 == 0 then assert(v==nil) else assert(v[1]==i and v[2]==batch) end
    end
    assert(owner[11024][1]==1024)
end
print("CURSOR sparse=39 dirty=60")
