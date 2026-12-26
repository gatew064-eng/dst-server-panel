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
local weak = setmetatable({}, {__mode="v"})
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
for i=1,64 do tick() end
assert(verify(a)==sum)
a=nil
collectgarbage("collect")
collectgarbage("collect")
assert(next(weak)==nil)
sample("released")
local b=fill(3000)
collectgarbage("collect")
local final=verify(b)
assert(final==4501500 and sum==72006000)
return sum+final
