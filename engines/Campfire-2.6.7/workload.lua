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
-- A filter must see live listener and component changes, including
-- false-valued component fields and dynamically overridden dispatch.
do
    local comp={}
    local inst={components={actor=comp},event_listeners={}}
    local ents={[1]=inst}
    local function expect(rc,bits,missing)
        local a,b,c=filters(ents)
        assert(a==rc and b==bits and c==missing, a..":"..b..":"..c)
    end
    expect(1,7,1)
    inst.event_listeners.move_dirty={}
    comp.OnUpdate=false
    expect(1,6,0)
    inst.event_listeners.health_dirty=true
    comp.OnUpdate=nil
    expect(1,2,1)
    inst.PushEvent=function() end
    expect(0,0,1)
    inst.PushEvent=nil
    inst.event_listeners.move_dirty=false
    expect(1,3,1)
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
-- Keep generated handlers alive, like independently loaded Lua packages.
-- Alternate instance overrides, class edits and __index functions after
-- the call sites warm up. Each result is checked, including false values.
b=nil
collectgarbage("collect")
sample("before_handlers")
do
    local function base(self,x) return self.id+x end
    local function alt(self,x) return self.id-x end
    local cls={step=base}
    cls.__index=cls
    local wrappers={}
    local obj=setmetatable({id=113,enabled=false},cls)
    for i=1,128 do
        local src=[[
            return function(a,b,c,d,e,inst,x)
                local rec={id=inst.id,active=inst.enabled,weight=x,phase=a,bias=b,
                           count=c,priority=d,elapsed=e,other=inst.id}
                local prev=inst.scale
                inst.scale=x
                return inst:step(x)+rec.id+rec.other+inst.scale+OFFSET,prev,rec.active
            end
        ]]
        local fn=assert(loadstring(src,"@handler_"..i))()
        setfenv(fn,{OFFSET=i})
        wrappers[i]=fn
    end
    local prev=nil
    for pass=1,22 do
        if pass==13 then obj.step=alt end
        if pass==15 then obj.step=nil; cls.step=alt end
        if pass==17 then cls.step=base; obj.enabled=true end
        if pass==18 then
            for n=1,75 do obj["extra_"..n]=n end
        end
        if pass==19 then setmetatable(obj,{__index=function(_,k) if k=="step" then return alt end end}) end
        if pass==21 then setmetatable(obj,cls) end
        local negative=(pass>=13 and pass<=16) or (pass>=19 and pass<=20)
        for i,fn in ipairs(wrappers) do
            if pass==20 then getfenv(fn).OFFSET=i+100 end
            local x=i+pass
            if pass>=7 and pass<=11 then tick() end
            local val,old,active=fn(1,2,3,4,5,obj,x)
            assert(val==339+(negative and 0 or 2*x)+i+(pass>=20 and 100 or 0))
            assert(old==prev and active==(pass>=17))
            prev=x
        end
    end
    collectgarbage("collect")
    sample("handlers")
    -- Unique variable-size strings. No string interning benefit between entries.
    local labels={}
    for i=1,12000 do labels[i]=string.rep("m",256+(i*37)%1240).."/"..i end
    collectgarbage("collect")
    sample("labels")
    for i=1,#labels do assert(labels[i]==string.rep("m",256+(i*37)%1240).."/"..i) end
    assert(#wrappers==128)
end
-- Hot entity counters, rehash, a proxy and arithmetic coercion. No timers.
do
    local function update(inst, dt)
        inst.elapsed = inst.elapsed + dt
        inst.remaining = inst.remaining - 1
        inst.scale = inst.scale * 0.5
    end
    local t={elapsed=0,remaining=120,scale=1}
    sample("before_updates")
    for i=1,120 do
        if i<=16 then tick() end
        if i==64 then for j=1,32 do t["other"..j]=j end end
        update(t,0.5)
        assert(t.elapsed==i*0.5 and t.remaining==120-i and t.scale==2^(-i))
    end
    local view=setmetatable({},{__index=t,__newindex=t})
    update(view,2)
    assert(rawget(view,"elapsed")==nil and t.elapsed==62 and t.remaining==-1)
    t.elapsed="15"
    update(t,"3")
    assert(t.elapsed==18 and t.remaining==-2 and t.scale==2^(-122))
    sample("after_updates")
end
-- Offline data probe only. Set CAMP_MOD_SAMPLE=1 with a trusted data.lua.
if os.getenv("CAMP_MOD_SAMPLE")=="1" then dofile("mod-data.lua") end
-- Read after a timer update must observe proxy writes; chained component
-- lookup must also survive a change in receiver size and inherited fields.
do
    local function run(inst, dt)
        local t = inst.components.timer
        t.left = t.left - dt
        return t.left
    end
    local function make(id, v)
        return {id=id,value=v,running=true,priority=2}
    end
    collectgarbage("collect")
    sample("factory_empty")
    local rows={}
    local x={left=1000}
    local obj={components={timer=x}}
    for i=1,4096 do
        if i<=24 then tick() end
        if i==50 then for j=1,30 do obj['field'..j]=j end end
        assert(run(obj,.5)==1000-i*.5)
        rows[i]=make(i,i*3)
    end
    collectgarbage("collect")
    sample("factory_live")
    local reads=0
    local proxy=setmetatable({},{
        __index=function() reads=reads+1; return x.left end,
        __newindex=function(_,_,v) x.left=v+9 end
    })
    local p=setmetatable({}, {__index={components={timer=proxy}}})
    local orig=x.left
    assert(run(p,2)==orig+7 and reads==2)
    assert(make(1,nil).value==nil)
    for i,t in ipairs(rows) do assert(t.id==i and t.value==i*3 and t.running and t.priority==2) end
    rows[1].value=nil
    rows[1][7]=true
    assert(rows[2].value==6 and rows[1][7] and rows[1].value==nil)
end
-- Standalone behavior tree with live class changes, independent state
-- and dense-to-mixed conversion. Nothing here runs in a game room.
do
    local Node={}
    Node.__index=Node
    function Node:Step(dt)
        self.age=self.age+dt
        self.ticks=self.ticks+1
        if self.child then self.child:Step(dt) end
    end
    function Node:SaveStatus()
        self.saved=self.status
        if self.child then self.child:SaveStatus() end
    end
    local function dispatch(x,dt)
        x:Step(dt)
        x:SaveStatus()
    end
    local function object(i)
        local t=setmetatable({},Node)
        t.age=0
        t.ticks=0
        t.status="running"
        t.id=i
        t.enabled=true
        t.weight=2
        t.last=false
        t.limit=20
        t.saved=false
        t.child=false
        return t
    end
    local function order(t)
        local names={}
        for k in pairs(t) do names[#names+1]=k end
        return table.concat(names,"/")
    end
    collectgarbage("collect")
    sample("tree_empty")
    local rows={}
    for i=1,8192 do
        if i<=24 then tick() end
        rows[i]=object(i)
    end
    collectgarbage("collect")
    sample("tree_live")
    local reference=order(rows[1])
    for i=1,#rows do
        assert(order(rows[i])==reference and rows[i].id==i)
    end
    local root,leaf=rows[8192],rows[8191]
    root.child=leaf
    for i=1,1024 do dispatch(root,0.25) end
    assert(root.age==256 and leaf.ticks==1024 and leaf.saved=="running")
    for i=8128,8192 do
        assert(native_field(rows[i],"id")==i and native_field(rows[i],"saved")==rows[i].saved)
    end
    leaf.Step=function(self,dt) self.age=self.age+2*dt end
    dispatch(root,4)
    assert(root.age==260 and leaf.age==264 and leaf.ticks==1024)
    leaf.Step=nil
    Node.Step=function(self,dt) self.age=self.age-dt end
    dispatch(leaf,5)
    assert(leaf.age==259 and rows[8190].age==0)
    leaf.status=nil
    leaf[7]=true
    collectgarbage("collect")
    assert(leaf[7] and leaf.status==nil and root.status=="running" and root.child==leaf)
    local proxy=setmetatable({}, {__index=function(_,key)
        if key=="Step" then return function(_,dt) leaf.age=leaf.age+dt end end
        return function() leaf.saved="proxy" end
    end})
    dispatch(proxy,3)
    assert(leaf.age==262 and leaf.saved=="proxy")
end
-- Native entity selection keeps duplicates and misses, including a
-- partial final batch. Check both small and large numeric hash parts.
do
    local ids={0,1,7,17,4097,2147483649,4294967295,8,65537,1,7,2,1234567,4098,4097,4096,4999}
    local function scan(map)
        local result=gather(map)
        for i,k in ipairs(ids) do
            if result[i]~=rawget(map,k) then
                error("gather mismatch "..i.." id "..k.." got "..tostring(result[i]).." need "..tostring(rawget(map,k)))
            end
        end
    end
    local t={[-0.0]=false,[1]="one",[2]="two",[7]={},[4097]=true,[2147483649]=-2,[4294967295]="max"}
    for i=1,50 do t[1000000+i]=i end
    scan(t)
    for i=1,5000 do t[1000000+i]=i end
    t[17]=true
    t[7]=nil
    t[4999]="tail"
    scan(t)
    for i=1,5000 do assert(rawget(t,1000000+i)==i) end
    local f=setmetatable({n=1},{__call=function(x,v) return x.n+v end})
    local function spread(a,b) return a,b end
    local function call(x,...) return x(...) end
    local function fixed(x) local a=x(3); local b=x(spread(5,7)); return a+b end
    for i=1,128 do
        assert(fixed(f)==10 and fixed(math.abs)==8)
        assert(call(f,i)==i+1 and call(math.abs,-i)==i)
    end
end
-- Private tables built incrementally by a mod. Compare every layout
-- with the ordinary hash path (a weak metatable and numeric values).
do
    local names={}
    for i=1,33 do names[i]="cfg_"..i end
    local function fill(row,n,v)
        for j=1,n do row[names[j]]=v+j end
        return row
    end
    local function order(row)
        local keys={}
        for k in pairs(row) do keys[#keys+1]=tostring(k) end
        return table.concat(keys,"/")
    end
    local weak={__mode="v"}
    local sizes={1,2,3,5,8,9,12,16,17,20,25,33}
    local ref={}
    for _,n in ipairs(sizes) do
        ref[n]=order(fill(setmetatable({},weak),n,0))
    end
    collectgarbage("collect")
    sample("private_empty")
    local records={}
    for i=1,3072 do
        local n=sizes[1+(i-1)%#sizes]
        records[i]=fill({},n,i)
    end
    collectgarbage("collect")
    sample("private_live")
    for i,row in ipairs(records) do
        local n=sizes[1+(i-1)%#sizes]
        assert(order(row)==ref[n] and row[names[n]]==i+n)
    end
    local row=records[3069]
    local hit=0
    setmetatable(row,{__newindex=function(t,k,v)
        hit=hit+1
        rawset(t,k,v+1)
    end})
    local function write(obj,v) obj.cfg_1=v end
    for i=1,128 do write(row,i) end
    assert(row.cfg_1==128 and hit==0)
    row.cfg_1=nil
    write(row,10)
    assert(row.cfg_1==11 and hit==1)
    row[8]=22
    collectgarbage("collect")
    assert(row[8]==23 and row.cfg_2==3071 and hit==2)
    assert(records[3057].cfg_1==3058)
    -- One compiled access site sees different layouts and a dictionary.
    local function advance(t,v)
        local before=t.cfg_1
        t.cfg_1=t.cfg_1+1
        assert(t.cfg_1==before+1)
        t.cfg_1=v
        return t.cfg_1
    end
    local a,b,c=records[3070],records[3068],{[17]=42,other=6,cfg_1=3}
    for i=1,256 do
        assert(advance(a,i)==i and advance(b,-i)==-i and advance(c,i+2)==i+2)
    end
    assert(a.cfg_1==256 and b.cfg_1==-256 and c.other==6 and c[17]==42)
    -- Growth after a hole must preserve all remaining keys.
    local long=records[3058]
    long.cfg_11=nil
    long.extra=17
    assert(long.cfg_11==nil and long.extra==17 and long.cfg_20==3078)
end
-- Native field scan, including the end of a second batch and a live
-- override after a negative result. Both array and string maps occur.
do
    local mt={}
    mt.__index=mt
    for _,array in ipairs({false,true}) do
        local parts={}
        local map={[1]={components=parts,event_listeners={}}}
        for i=1,39 do parts[array and i or "part_"..i]=setmetatable({},mt) end
        local function check(want)
            local _,_,r=filters(map)
            assert(r==want)
        end
        local last=parts[array and 39 or "part_39"]
        check(1)
        last.OnUpdate=true
        check(0)
        last.OnUpdate=nil
        mt.OnUpdate=true
        check(0)
        mt.OnUpdate=nil
        check(1)
    end
end
-- Real writes must remain visible when the same JIT site alternates
-- plain tables, trained record factories, holes and metatables.
do
    local function make12(n)
        return {a=n,b=2,c=3,d=4,e=5,f=6,g=7,h=8,i=9,j=10,k=11,l=12}
    end
    local function make16(n)
        return {a=n,b=2,c=3,d=4,e=5,f=6,g=7,h=8,i=9,j=10,k=11,l=12,m=13,n=14,o=15,p=16}
    end
    local function step(t,dt)
        t.a=t.a+dt
        t.c=t.c-1
        t.d=t.d*2
        return t.a,t.c,t.d
    end
    local function order(t)
        local s=""
        for k in pairs(t) do s=s..k end
        return s
    end
    local a,b=order(make12(1)),order(make16(1))
    for i=1,256 do
        local t=make12(i)
        local u=make16(i)
        assert(order(t)==a and order(u)==b and t.l==12 and u.p==16)
        local v,w,x=step(i%2==0 and t or u,3)
        assert(v==i+3 and w==2 and x==8)
        assert(t.a+u.a==2*i+3)
    end
    assert(make12(nil).a==nil and make16(nil).a==nil)
end
return sum+final
