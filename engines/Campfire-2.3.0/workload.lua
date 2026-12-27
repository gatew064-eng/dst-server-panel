-- Exercise JIT guards across environment changes, rehash and __index.
local function compute(x) return counter + x + counter + x + counter end
for i=1,16 do
    local env = setmetatable({counter=i},{__index=function(_, k)
        if k=="counter" then return 37 end
    end})
    setfenv(compute,env)
    for k=1,80 do
        env["unused"..k]=k
        assert(compute(k)==3*i+2*k)
    end
    env.counter=nil
    assert(compute(5)==121)
    env.counter=10
    assert(compute(1)==32)
end
-- A shared method hint must follow the current table through growth,
-- replacement, __index and __newindex. Invoke both C and Lua helpers.
local function touch(t, step)
    t.value=step(t.value)
    return t.value
end
local function advance(v) return v+1 end
local box={value=1}
local proxy=setmetatable({},{__index=box,__newindex=box})
for i=1,160 do
    local t=i%2==1 and proxy or {value=i}
    if i%5==0 then for j=1,24 do t["prop"..j]=j end end
    local before=t.value
    local step=i%3==0 and math.abs or advance
    assert(touch(t,step)==step(before))
    if i%2==1 then assert(rawget(t,"value")==nil and box.value==step(before)) end
end
local weak = setmetatable({}, {__mode="v"})
-- Hold sparse and dense references across SIMD boundaries. Weak values
-- must stay visible while rooted and disappear after the strong owner.
do
    local mixed={}
    for i=1,257 do mixed[i]=i/3 end
    for _,i in ipairs{1,8,31,32,33,63,64,65,129,224,256,257} do
        mixed[i]={position=i}
        weak[i]=mixed[i]
    end
    collectgarbage("collect")
    for _,i in ipairs{1,8,31,32,33,63,64,65,129,224,256,257} do
        assert(weak[i] and weak[i].position==i)
    end
end
collectgarbage("collect")
assert(next(weak)==nil)
-- Common prefixes, distinct endings and freshly interned C API keys.
-- Reuse and resize the shape index, including single-to-many edges.
do
    local cache={}
    for i=1,180 do
        local key="kind_"..i
        for j=1,4 do
            local t={}
            t.id=i
            t[key]=j
            t["tail_"..i]=i+j
            cache[i]=t
        end
    end
    collectgarbage("collect")
    for i,t in ipairs(cache) do
        assert(native_field(t,"kind_"..i)==4)
        assert(native_field(t,"tail_"..i)==i+4)
        assert(native_field(t,"absent_"..i)==nil)
    end
end
collectgarbage("collect")
for i=1,180 do
    local k="absent_"..i
    assert(native_field({[k]=i},k)==i)
end
local function fill(n)
    local a={}
    for i=1,n do
        local t={}
        for j=1,2^(5+i%3) do t[j]=i+j end
        a[i]={values=t, label=string.rep("a",184 + (i%8)*41)..i}
        if i%16==0 then
            local obj={id=i}
            weak[i]=obj
            t[17+i%13]=obj
        end
    end
    return a
end
local function verify(a)
    local sum=0
    for i=1,#a do
        local t=a[i].values
        sum=sum+t[1]-1
        assert(t[#t]==#t+i)
        if i%16==0 then
            assert(weak[i] and t[17+i%13].id==i and weak[i]==t[17+i%13])
        end
    end
    assert(sum==#a*(#a+1)/2)
    return sum
end
-- Repeated native reads, changes to fields sharing the same name length,
-- inherited properties, weak references, shape growth and next() order.
local function record(i)
    local t={}
    t.health=i
    t.hunger=i+1
    t.heat=i+2
    t.height=i+3
    t.owner=i+4
    t.tag=i+5
    t.x=i+6
    t.y=i+7
    t.z=i+8
    t.age=i+9
    t.charge=i+10
    return t
end
local records={}
for i=1,700 do
    local t=record(i)
    assert(native_field(t,"health")==i)
    assert(native_field(t,"hunger")==i+1)
    assert(native_field(t,"height")==i+3)
    assert(native_field(t,"age")==i+9)
    if i%3==0 then t.health=nil; setmetatable(t,{__index=function() return 91 end}); assert(native_field(t,"health")==91) end
    if i%4==0 then
        for k=1,45 do t["v"..k]=i+k end
        assert(native_field(t,"age")==i+9)
    end
    local total=0
    for k,v in pairs(t) do total=total+v end
    assert(total==11*i+55-(i%3==0 and i or 0)+(i%4==0 and 45*i+1035 or 0))
    records[i]=t
end
local a=fill(12000)
collectgarbage("collect")
local sum=verify(a)
for i=1,#records do assert(native_field(records[i],"age")==i+9) end
records=nil
sample("live")
local read_frames=starvejit and starvejit.campfire_frames
if read_frames then read_frames(true) end
local frame_tick=starvejit and starvejit.campfire_tick
for i=1,64 do
    tick()
    if frame_tick then frame_tick() end
    if i%2==0 then tick() end -- extra JIT resets must not count as game steps
end
if read_frames then
    local count,late,stalled,peak,span=read_frames(true)
    assert(count==63 and stalled<=late and late<=count and peak<=span)
    read_frames(false)
end
assert(verify(a)==sum)
a=nil
collectgarbage("collect")
collectgarbage("collect")
assert(next(weak)==nil)
sample("released")
-- Interleave persistent data and short-lived strings. A survivor can
-- keep a 64 KiB chunk in use. Free pages must not include the survivor.
do
    local fragments={}
    local function fresh(i) return string.rep("k",486)..string.format("%08d",i) end
    for i=1,8192 do fragments[i]=fresh(i) end
    for i=1,8192 do if i%80~=0 then fragments[i]=nil end end
    collectgarbage("collect")
    collectgarbage("collect")
    sample("fragmented")
    for i=1,8192 do
        if i%80~=0 then fragments[i]=fresh(i+8192)
        else assert(fragments[i]==fresh(i)) end
    end
    collectgarbage("collect")
    for i=1,8192 do assert(fragments[i]==fresh(i%80==0 and i or i+8192)) end
    sample("reused")
end
collectgarbage("collect")
local b=fill(3000)
collectgarbage("collect")
local final=verify(b)
assert(final==4501500 and sum==72006000)
return sum+final
