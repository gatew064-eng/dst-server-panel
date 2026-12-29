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
    assert(count==63 and stalled<=late and late<=count and peak<=span,
        string.format("frame counts %s %s %s peak %s span %s",count,late,stalled,peak,span))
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
    local sparse={}
    for i=1,300 do sparse[1000000+i]=i end
    sparse[0]=true
    sparse[4097]="entity"
    sparse[4294967295]="last"
    scan(sparse)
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
-- A shared field index must never share the contents. Compare a live
-- resize and a literal factory with the original untrained order.
do
    local function order(t)
        local keys={}
        for k in pairs(t) do keys[#keys+1]=tostring(k) end
        return table.concat(keys,"|")
    end
    local function one(x) return {item=x} end
    local function wide(x)
        return {a=x,b=2,c=3,d=4,e=5,f=6,g=7,h=8,i=9,j=10,k=11,l=12,
                m=13,n=14,o=15,p=16,q=17,r=18,s=19,t=20,u=21,v=22,
                w=23,x=24,y=25,z=26,aa=27,ab=28,ac=29,ad=30,ae=31,
                af=32,ag=33,ah=34,ai=35,aj=36}
    end
    local function fill(t,v)
        for j=1,42 do t["wide_key_"..j]=v+j end
        return t
    end
    local reference=fill(setmetatable({},{__mode="v"}),0)
    local original=order(wide(1))
    local saved={}
    for i=1,160 do
        local t=wide(i)
        assert(t.a==i and t.aj==36 and order(t)==original)
        local s=one(t)
        s.next=i
        assert(s.item.a==i and s.next==i)
        saved[i]=fill({},i)
    end
    collectgarbage("collect")
    local t=saved[160]
    assert(order(t)==order(reference) and t.wide_key_35==195)
    for _,r in ipairs{reference,t} do
        r.wide_key_3=nil
        r.added=7
        r[13]=false
    end
    assert(order(t)==order(reference) and saved[159].wide_key_3==162)
    assert(t.wide_key_3==nil and t.added==7 and t[13]==false)
    assert(one(nil).item==nil and wide(nil).a==nil)
end
-- Same hot update site, different field layouts, and an inherited
-- value when the key is actually absent from the current receiver.
do
    local function a(v) return {life=v,owner=1,time=2} end
    local function b(v) return {life=v,type=3,other=4,delta=5} end
    local function c(v) return {index=v,life=v,name="old"} end
    local function d(v) return {index=v,label=9,item=11} end
    local function update(t,dt)
        t.life=t.life-dt
        return t.life
    end
    local function overwrite(t,n)
        t.life=n
        return t.life
    end
    for i=1,100 do a(i) b(i) c(i) d(i) end
    local boxes={a(10),b(11),c(12),{[34]=9,life=13}}
    for i=1,160 do
        local obj=boxes[1+(i-1)%4]
        assert(overwrite(obj,i)==i and update(obj,2)==i-2)
    end
    assert(boxes[3].index==12 and boxes[4][34]==9)
    local hits=0
    local shadow=setmetatable(d(3),{
        __index={life=99},
        __newindex=function(t,k,v) hits=hits+1 rawset(t,k,v+1) end
    })
    assert(update(shadow,4)==96 and hits==1 and shadow.index==3)
    boxes[2].life=nil
    assert(overwrite(boxes[2],88)==88)
    collectgarbage("collect")
end
-- Repeated rows with retired fields, collision chains and private writes.
-- Compare the actual traversal both sides of GC and a structural edit.
do
    local fields={}
    for j=1,25 do fields[j]="entry_field_"..j end
    local function make(i)
        local t={}
        for j=1,25 do t[fields[j]]=j+i end
        t[fields[4]]=nil
        t[fields[11]]=nil
        return t
    end
    local function order(t)
        local ks={}
        for k in pairs(t) do ks[#ks+1]=tostring(k) end
        return table.concat(ks,"/")
    end
    local rows={}
    collectgarbage("collect")
    sample("resident_empty")
    for i=1,2048 do rows[i]=make(i) end
    local a,b=rows[2047],rows[2048]
    local expected=order(a)
    local before=next(a,fields[4])
    collectgarbage("collect")
    sample("resident_live")
    assert(order(a)==expected and order(b)==expected and next(a,fields[4])==before)
    assert(rawget(a,fields[11])==nil and a[fields[10]]==2057)
    a[fields[2]]=false
    assert(a[fields[2]]==false and b[fields[2]]==2050)
    local h=0
    setmetatable(a,{__index=function() return "gone" end,
        __newindex=function(t,k,v) h=h+1 rawset(t,k,v+1) end})
    assert(a[fields[11]]=="gone")
    a[fields[11]]=41
    assert(h==1 and a[fields[11]]==42 and b[fields[11]]==nil)
    local function hash(t)
        local r=0
        for k in pairs(t) do
            local s=tostring(k)
            for i=1,#s do r=(r*251+s:byte(i))%2147483647 end
        end
        return r
    end
    b[8]="mixed"
    b.more=33
    assert(b[8]=="mixed" and b.more==33 and b[fields[19]]==2067)
    print("resident_order",hash(a),hash(b),#rows)
    rows[73][fields[2]]=nil
    collectgarbage("collect")
    assert(rows[73][fields[2]]==nil and rows[74][fields[2]]==76)
end
-- Binary and non-ASCII strings. Exercise both layouts in the same
-- chains, the slab boundary, GC of alternate keys and re-interning.
do
    local a,b={},{}
    local function name(i)
        return tostring(i).."\000"..string.rep(string.char(193+i%33),i%1631)
    end
    for i=1,3262 do
        local s=name(i)
        a[s]=i
        b[i]=s
    end
    for i=1,3262,2 do a[b[i]]=nil b[i]=nil end
    collectgarbage("collect")
    for i=1,3262 do
        local s=name(i)
        assert(#s==#tostring(i)+1+i%1631 and s:byte(#tostring(i)+1)==0)
        if i%2==0 then
            assert(b[i]==s and a[s]==i and ("!"..s):sub(2)==s)
        else
            assert(a[s]==nil)
            a[s]=i
        end
    end
    collectgarbage("collect")
    for i=1,3262 do assert(a[name(i)]==i) end
end
-- Each row has a different key set. Include two common keys at
-- different positions to exercise alternating method/trace caches.
do
    local function label(i,j) return "field_"..i.."_"..j end
    local function create(i)
        local r={}
        if i%2==0 then r.enabled=i end
        for j=1,18 do r[label(i,j)]=i+j end
        if i%2==1 then r.enabled=i end
        r.state={value=i}
        return r
    end
    local function visit(r)
        local list={}
        for k in pairs(r) do list[#list+1]=k end
        return table.concat(list," ")
    end
    collectgarbage("collect")
    sample("unique_empty")
    local rows={}
    for i=1,512 do rows[i]=create(i) end
    local order=visit(rows[19])
    collectgarbage("collect")
    sample("unique_live")
    assert(visit(rows[19])==order)
    local function step(r,n)
        assert(r.enabled==n and r.state.value==n)
        r.enabled=r.enabled+1
    end
    for round=0,3 do
        for i,r in ipairs(rows) do
            step(r,i+round)
            assert(native_field(r,"enabled")==i+round+1)
            r.state.value=r.enabled
            assert(r[label(i,18)]==i+18)
        end
        collectgarbage("collect")
    end
    local a,b=rows[19],rows[20]
    a[label(19,3)]=nil
    a[17]=false
    assert(b[label(20,3)]==23 and a[label(19,3)]==nil)
    b.z=151
    collectgarbage("collect")
    assert(a[17]==false and b.z==151 and a.state.value==23)
    for i=21,512 do
        assert(rows[i].enabled==i+4 and rows[i][label(i,7)]==i+7)
    end
end
collectgarbage("collect")
sample("unique_after")
-- Unique fields plus retired keys. Check both next(t,deleted) and exact
-- enumeration, then reconstruct the hash with a new numeric key.
do
    local rows,keys,after,order={},{},{},{}
    local function walk(t)
        local out={}
        for k in pairs(t) do out[#out+1]=k end
        return table.concat(out,"/")
    end
    for i=1,256 do keys[i]="removed_"..i end
    collectgarbage("collect")
    sample("retired_empty")
    for i=1,256 do
        local t={}
        for j=1,21 do t["option_"..i.."_"..j]=i+j end
        t[keys[i]]=true
        t[keys[i]]=nil
        rows[i]=t
        after[i]=next(t,keys[i])
        order[i]=walk(t)
    end
    collectgarbage("collect")
    sample("retired_live")
    for i,t in ipairs(rows) do
        assert(next(t,keys[i])==after[i] and walk(t)==order[i])
        assert(rawget(t,keys[i])==nil)
        t[1]=i
        assert(t[1]==i and t["option_"..i.."_12"]==i+12)
    end
end
-- Reuse one hint across different maps, a structural edit and replacement.
do
    local a,b={},{}
    for i=1,2300 do a[65000+i]={enabled=true} b[65000+i]={} end
    for _,id in ipairs{65001,65257,2147483651,4294967295} do
        a[id]={enabled=true}
        b[id]={}
        assert(live_guid(a,id)==1 and live_guid(b,id)==0)
        a[id]=nil
        assert(live_guid(a,id)==-1)
        a[id]={}
        assert(live_guid(a,id)==0)
        a[id].enabled=true
        assert(live_guid(a,id)==1)
    end
    local function numeric(t,d)
        local v=t.n+d
        local w=100-t.n
        if v<t.bound then return w,v end
        return v,w
    end
    local state={n=-5,bound=10}
    for i=1,200 do
        local x,y=numeric(state,2)
        assert(x==105 and y==-3)
    end
    state.n="7"
    local x,y=numeric(state,4)
    assert(x==11 and y==93)
end
-- Exercise the same call site across native, variadic and __call paths.
-- No result must write nil even when replacing a previous true value.
do
    local function pair(v) return v,99 end
    local function empty(v) end
    local function many(...) return ... end
    local proxy=setmetatable({}, {__call=function(_,v) return v end})
    local function test(f,v)
        if f(v) then return true end
        return false
    end
    local function consume(f,v)
        local x=f(v)
        return x
    end
    local function pass(v)
        if v then return 1 end
        return 0
    end
    local function decay(t,m)
        for i=1,2 do
            t.n=t.n/m
            t.n=t.n/2
        end
        return t.n
    end
    local function update(t,m)
        t.n=t.n/m
        return t.n
    end
    for i=1,128 do
        assert(test(pair,0) and not test(pair,false) and not test(empty,true))
        assert(test(math.abs,-2) and not test(many,nil) and test(proxy,{}))
        assert(consume(pair,3)==3 and consume(empty,3)==nil and consume(many,false)==false)
        assert(pass(false)==0 and pass(nil)==0 and pass("")==1 and pass(0)==1)
        assert(decay({n=64},2)==4 and update({n=18},3)==6)
    end
    local hits=0
    local p=setmetatable({}, {__index=function() return "32" end,
        __newindex=function(_,k,v) assert(k=="n" and v==8) hits=hits+1 end})
    assert(update(p,4)=="32" and hits==1)
end
-- Immediate consumers of inherited, overridden and computed methods.
do
    local function query(t) return t:active() and t.weight or false end
    local function read(t) return t.weight + 2 end
    local function yes() return true end
    local function no() return false end
    local base={active=yes, weight=3}
    base.__index=base
    local derived=setmetatable({},base)
    derived.__index=derived
    local x=setmetatable({},derived)
    local calls=0
    local p=setmetatable({}, {__index=function(_,key)
        calls=calls+1
        if key=="active" then return yes end
        if key=="weight" then return 11 end
    end})
    for i=1,128 do
        assert(query(x)==3 and read(x)==5)
        assert(query(p)==11 and read(p)==13)
    end
    assert(calls==384)
    derived.active=no
    assert(not query(x))
    x.active=yes
    x.weight=7
    assert(query(x)==7 and read(x)==9)
    x.active=nil
    derived.active=nil
    assert(query(x)==7)
end
-- Compare hot #t traces to the VM's independent Lua C API boundary search.
-- Build before heating the reader. Removal, interior holes, hash-only and
-- mixed keys must not change which Lua 5.1 boundary was selected.
do
    local function measure(t) return #t end
    local tables={}
    local expected={}
    local rounds=0
    for n=0,47 do
        local t={marker=true}
        for j=1,n do t[j]=j end
        if n%2==0 then t[n]=nil end
        if n>=6 and n%3==0 then t[3]=nil; t[5]=nil end
        t[n+301]=true
        tables[#tables+1]=t
    end
    local function verify()
        for j,t in ipairs(tables) do expected[j]=ref_length(t) end
        for i=1,96 do
            for j,t in ipairs(tables) do
                assert(measure(t)==expected[j],"length changed")
                rounds=rounds+1
            end
        end
    end
    verify()
    for j,t in ipairs(tables) do t[1]=false; t[j+1]=true; t[j]=nil end
    verify()
    local sparse={}
    for i=1,480 do sparse["s"..i]=i end
    for i=1,480 do if i%23~=0 then sparse["s"..i]=nil end end
    for i=1,96 do
        local n=0
        for k,v in pairs(sparse) do n=n+v end
        assert(n==4830,"skipped non-empty entry")
    end
    assert(rounds==9216)
end
-- Hot next/nil guards over sparse components, including false, class
-- lookups, replacement, removed keys and an array prefix.
do
    local function step(t)
        local n=0
        for k,v in pairs(t) do
            if v.missing==nil and v.skip~=true then n=n+v.weight end
        end
        return n
    end
    local t={}
    for i=1,48 do
        t["unit"..i]={weight=i,skip=false,alive=true}
    end
    for i=1,96 do assert(step(t)==1176) end
    t.unit8.missing=false
    t.unit17=nil
    t.unit29.skip=true
    for i=1,96 do assert(step(t)==1122) end
    t[1]={weight=7}
    t[2]={weight=8}
    t.unit8.missing=nil
    for i=1,96 do assert(step(t)==1145) end
    collectgarbage("collect")
    assert(step(t)==1145)
end
-- Closures share one mutable cell but retain independent instances.
-- Round-trip an ordinary function, then a preserved native 5.1 body.
do
    local function pair(x)
        return function(d) x=x+d return x end, function() return x end
    end
    local function plain(n) local doubled=n*2 return doubled+7 end
    local copy=assert(loadstring(string.dump(plain)))
    assert(copy(8)==23)
    local saved=string.dump(copy)
    assert(assert(loadstring(saved))(9)==25 and string.dump(copy)==saved)
    collectgarbage("collect")
    sample("closure_empty")
    local rows={}
    for i=1,1536 do rows[i]={pair(i)} end
    collectgarbage("collect")
    sample("closure_live")
    for i,row in ipairs(rows) do
        assert(row[2]()==i and row[1](3)==i+3 and row[2]()==i+3)
    end
    if debug and debug.getupvalue and debug.setupvalue then
        local name,v=debug.getupvalue(rows[1][2],1)
        assert(name=="x" and v==4 and debug.setupvalue(rows[1][1],1,17)=="x")
        assert(rows[1][2]()==17 and rows[2][2]()==5)
    end
end

-- Object records with a detached inline hash, a shared class and a
-- private extension. Growing, removing and mixing in array keys must
-- leave lookup and iteration identical after collection.
do
    local cls={}
    cls.__index=cls
    function cls:tick(d) self.count=self.count+d return self.count end
    local function make(i)
        local obj=setmetatable({count=i,x=1,y=2,z=3},cls)
        obj.a=4 obj.b=5 obj.c=6 obj.d=7 obj.e=false
        obj.f=9 obj.g=10
        if i%2==1 then obj["extra"..i]=i end
        return obj
    end
    local function keys(t)
        local out={}
        for k,v in pairs(t) do out[#out+1]=k end
        return table.concat(out,",")
    end
    collectgarbage("collect")
    sample("component_empty")
    local rows={}
    for i=1,1024 do rows[i]=make(i) end
    local a,b=keys(rows[15]),keys(rows[16])
    collectgarbage("collect")
    sample("component_live")
    assert(keys(rows[15])==a and keys(rows[16])==b)
    for i,obj in ipairs(rows) do
        assert(obj:tick(4)==i+4 and obj.e==false and obj.g==10)
        if i%2==1 then assert(obj["extra"..i]==i) end
        obj.b=nil
        obj[2]=i
        obj.extra=33
        assert(obj.b==nil and obj[2]==i and obj.extra==33 and obj:tick(1)==i+5)
    end
    collectgarbage("collect")
    assert(rows[1].extra1==1 and rows[16].count==21)
end
-- Dynamic field loads must observe collisions, deletion, false, and
-- fallback via a metatable even when the string miss guard is hoisted.
do
    local keys, t = {}, {marker=true}
    for i=1,113 do keys[i]="event_"..i end
    local function get(obj, key) return obj[key] end
    for i=1,3200 do
        local key=keys[1+i%113]
        if i%11==0 then t[key]=false elseif i%3==0 then t[key]=i else t[key]=nil end
        assert(get(t,key)==rawget(t,key))
    end
    local meta=setmetatable({}, {__index=function(_,k) return k end})
    for _,key in ipairs(keys) do assert(get(meta,key)==key) end
end

-- Optional local fixture. The unmodified game file stays outside the
-- source bundle. Only the verified file name gets the specialization.
do
    local path=os.getenv("CAMP_SIMUTIL_PATH")
    if path and path~="" then
        local f=assert(io.open(path,"rb"))
        local source=f:read("*a")
        f:close()
        local function instantiate(name)
            local env=setmetatable({
                PI=math.pi,TWOPI=2*math.pi,
                Vector3=function(x,y,z) return {x=x,y=y,z=z} end,
            }, {__index=_G})
            local chunk=assert(loadstring(source,"@"..name))
            setfenv(chunk,env)()
            return env
        end
        local a,b=instantiate("reference.lua"),instantiate("simutil.lua")
        local active=false
        for i=1,16 do
            local k,v=debug.getupvalue(b.FindValidPositionByFan,i)
            if k=="_cf_nav" and v==type then active=true end
        end
        assert(active,"fan specialization inactive")
        local function compare(n,stop)
            local angles={}
            local p,u,v=a.FindValidPositionByFan(5.75,3.25,n,function(o)
                angles[#angles+1]=o
                return #angles==stop
            end)
            local k=0
            local q,x,y=b.FindValidPositionByFan(5.75,3.25,n,function(o)
                k=k+1
                assert(o.x==angles[k].x and o.z==angles[k].z)
                return k==stop
            end)
            assert(#angles==k and u==x and v==y and (p~=nil)==(q~=nil))
        end
        for _,n in ipairs({1,2,3,7,8,9,16,127,128,129}) do
            compare(n,0)
            compare(n,1)
            compare(n,n)
        end
        local source={IsValid=function()return true end,
                      Transform={GetWorldPosition=function()return 0,0,0 end}}
        local function candidate(n)
            return {id=n,entity={IsVisible=function()return n~=2 end}}
        end
        local c,d,e=candidate(2),candidate(3),candidate(4)
        local z={source,c,d,e}
        local calls=0
        local function accept(v,s)
            calls=calls+1
            assert(s==source)
            return v.id==4
        end
        b.TheSim={FindEntities=function()return ipairs,false,source,c,d,e end}
        assert(b.FindEntity(source,1,accept)==e and calls==2)
        b.TheSim.FindEntities=function()return z end
        assert(b.FindEntity(source,1,accept)==e and calls==4)
        local iter=0
        b.ipairs=function(t) iter=iter+1 return ipairs(t) end
        compare(8,3)
        assert(iter==1,"mod iterator bypassed")
        print("FAN OK")
    end
end

-- Explicit static graph. Test route recovery, guarded fallback and
-- reentrant, GC-owned storage. Unknown mask follows x-major order.
do
    local open=starvejit and starvejit.campfire_astar
    if open then
        assert(not open(function() end))
        assert(not open(0,0,16385,1,0,0,1,0))
        local step=assert(open(-2,0,7,6,-2,1,4,1))
        local function valid(x,y)
            return x>=-2 and x<=4 and y>=0 and y<=5 and (x~=1 or y==5)
        end
        local x,y,ask=step()
        local rounds=0
        while type(x)=="number" do
            rounds=rounds+1
            assert(rounds<=42)
            local bit,yes=1,0
            for dx=-1,1 do for dy=-1,1 do
                if dx~=0 or dy~=0 then
                    if ask%(bit*2)>=bit and valid(x+dx,y+dy) then yes=yes+bit end
                    bit=bit*2
                end
            end end
            if rounds==2 then collectgarbage("collect") end
            x,y,ask=step(yes)
        end
        assert(x==true and y==8)
        local a,b=4,1
        for i=1,y+1 do
            local u,v=step()
            assert(valid(u,v) and math.max(math.abs(a-u),math.abs(b-v))<=1)
            a,b=u,v
        end
        assert(a==-2 and b==1 and step()==nil)
        local edge=open(0,0,2,2,0,0,1,1)
        assert(edge()==0 and edge(1)==nil)
        print("ASTAR OK")
    end
end

-- Arrays, holes and string tails must retain pairs/next key order.
do
    local function capture(row)
        local result=0
        for k,v in pairs(row) do
            result=(result*13+v+(type(k)=="number" and k or 555))%104729
        end
        return result
    end
    local rows={{},{1,2,3,4},{1,2,3,4,5,6,7,8,9,10},{[0]=12,11,12,13,label=91}}
    rows[3][3],rows[3][8]=nil,nil
    for j=1,100 do
        for _,row in ipairs(rows) do
            local result,k,v=0,nil,nil
            repeat
                k,v=next(row,k)
                if k then result=(result*13+v+(type(k)=="number" and k or 555))%104729 end
            until not k
            assert(result==capture(row))
        end
    end
end

-- Optional local game chunks. No game or mod data are distributed.
do
    local path=os.getenv("CAMP_TREE_PATH")
    if path and path~="" then
        local f=assert(io.open(path,"rb"))
        local src=f:read("*a")
        f:close()
        local function fixture(name)
            local env=setmetatable({Class=function()return {}end,require=function()end},{__index=_G})
            setfenv(assert(loadstring(src,"@"..name)),env)()
            local cls=env.BehaviourNode
            local function make(state,children) return setmetatable({status=state,children=children},{__index=cls})end
            local leaf=make(env.SUCCESS)
            local branch=make(env.FAILED,{leaf})
            local custom=make(env.RUNNING)
            local root=make(env.RUNNING,{branch,custom})
            local order=""
            function custom:SaveStatus() order=order.."s" cls.SaveStatus(self) end
            function custom:Step() order=order.."t" cls.Step(self) end
            function custom:Reset() order=order.."r" cls.Reset(self) end
            root:SaveStatus()
            assert(root.lastresult==env.RUNNING and leaf.lastresult==env.SUCCESS)
            root:Step()
            assert(leaf.status==env.READY and branch.status==env.READY)
            root:Reset()
            assert(custom.status==env.READY and root.status==env.READY)
            -- SaveStatus traverses every child, even across holes and
            -- string keys. Step and Reset retain the stock ipairs rules.
            local hole=make(env.FAILED)
            local named=make(env.RUNNING)
            local sparse=make(env.RUNNING,{[1]=leaf,[3]=hole,special=named})
            local parent=make(env.RUNNING,{sparse})
            parent:SaveStatus()
            assert(hole.lastresult==env.FAILED and named.lastresult==env.RUNNING)
            local sleeps=""
            local function delay(a,label,n)
                a.status=env.RUNNING
                function a:GetSleepTime() sleeps=sleeps..label return n end
            end
            delay(leaf,"l",5)
            delay(branch,"b",3)
            delay(root,"r",4)
            function custom:GetTreeSleepTime() sleeps=sleeps.."c" return 0 end
            custom.status=env.RUNNING
            assert(root:GetTreeSleepTime()==0 and sleeps=="lbcr")
            sleeps=""
            function branch:GetTreeSleepTime() sleeps=sleeps.."x" return 2 end
            custom.status=env.READY
            assert(root:GetTreeSleepTime()==2 and sleeps=="xr")
            branch.GetTreeSleepTime=nil
            sleeps=""
            assert(root:GetTreeSleepTime()==3 and sleeps=="lbr")
            return order,debug.getupvalue(cls.SaveStatus,1)
        end
        local a=fixture("plain.lua")
        local b,k=fixture("behaviourtree.lua")
        assert(a=="str" and b==a and k=="_cf_save","behavior traversal or guard")
        print("TREE OK")
    end
    -- Stock tile predicates carry a source tag even in a VM with no
    -- active world. Releasing the compiled chunk must not free an
    -- unrelated shared bytecode body. Nothing from this file is executed.
    local tile=os.getenv("CAMP_TILE_PATH")
    if tile and tile~="" then
        local f=assert(io.open(tile,"rb"))
        assert(loadstring(f:read("*a"),"@tilegroups.lua"))
        f:close()
        collectgarbage("collect")
    end
    local path=os.getenv("CAMP_COMPONENT_PATH")
    if path and path~="" then
        local f=assert(io.open(path,"rb"))
        assert(loadstring(f:read("*a"),"@componentutil.lua"))
        f:close()
    end
end

-- The first cursor is a structural hint. Never return a retired slot
-- or a stale method, even after changing the instance or its class.
do
    local function first(t)
        for k,v in pairs(t) do return k,v end
    end
    local function row(i)
        return {radius=i, sense=i+1, level=i+2, tick=i+3, alive=false,
                phase=i+4, target=i+5, factor=i+6, mode=i+7}
    end
    local cls={}; cls.__index=cls
    local function old(self) return self.level+2 end
    local function new(self) return self.level-1 end
    local function run(t)
        local v=t:process()
        return v, t.absent, t.alive
    end
    local rows={}
    for i=1,192 do rows[i]=setmetatable(row(i),cls) end
    cls.process=old
    collectgarbage("collect")
    for epoch=1,24 do
        cls.process=(epoch%3==0) and new or old
        for i,t in ipairs(rows) do
            if epoch==8 then t.process=new end
            if epoch==12 then t.process=nil end
            if epoch==16 then t.absent=0 end
            if epoch==20 then t.absent=nil end
            local k,v=first(t)
            local a,b=next(t)
            assert(k==a and v==b)
            if epoch==4 then
                local prior=t[k]; t[k]=nil
                local k2,v2=first(t)
                local a2,b2=next(t)
                assert(k2==a2 and v2==b2 and k2~=k)
                t[k]=prior
            end
            local ans,missing,flag=run(t)
            local use_new=(epoch>=8 and epoch<12) or epoch%3==0
            assert(ans==i+(use_new and 1 or 4) and flag==false)
            assert(missing==((epoch>=16 and epoch<20) and 0 or nil))
        end
        if epoch%5==0 then tick() end
    end
    setmetatable(rows[1],{__index=function(_,k)
        if k=="process" then return old end
        if k=="absent" then return 7 end
    end})
    local a,b=run(rows[1]); assert(a==5 and b==7)
    print("CURSOR OK")
end

-- Numeric callback cursors cross the small-key boundary. Changes to
-- listeners during dispatch affect only the next event.
do
    local rows={}
    for i=1,96 do rows[i]=2*i end
    local function walk(t)
        local n=0
        for k,v in pairs(t) do assert(v==k*2) n=n+1 end
        return n
    end
    for i=1,180 do
        if i==90 then rows[61]=nil rows[65]=nil end
        assert(walk(rows)==(i<90 and 96 or 94))
    end
    -- The same iterator must cross the array/hash boundary, preserve
    -- non-contiguous keys and observe an erased hash node on the next pass.
    rows[0]=0
    for i=1,40 do rows["key"..i]=i end
    local function visit(t,keys)
        local n=0
        for k,v in pairs(t) do
            n=n+1
            assert(keys[n]==k and v==t[k])
        end
        return n
    end
    for i=1,2 do
        local keys={}
        for k in next,rows do keys[#keys+1]=k end
        for j=1,90 do assert(visit(rows,keys)==#keys) end
        rows.key3=nil
        rows.key17=nil
    end
    local snapshot=starvejit and starvejit.campfire_listeners
    if snapshot then
        local listeners,group={},{}
        listeners[{}]=group
        for i=1,8 do group[i]=function() return i end end
        local t={snapshot(listeners,pairs,ipairs,table.insert)}
        assert(#t==8)
        group[2]=nil
        assert(t[2]()==2 and t[8]()==8)
        assert(select("#",snapshot(listeners,pairs,ipairs,table.insert))==1)
        group[2]=t[2]
        group[9]=t[1]
        assert(select("#",snapshot(listeners,pairs,ipairs,table.insert))==0)
        assert(select("#",snapshot(listeners,pairs,next,table.insert))==0)
    end
end

-- A mod may replace the membership table or install __index during
-- OnUpdate. A previously empty table must not suppress the next lookup.
do
    local stopped, seen, k = {}, 0, {}
    local function tick(key)
        if not stopped[key] then seen=seen+1 end
    end
    for i=1,192 do tick(k) end
    stopped[k]=true
    tick(k)
    assert(seen==192)
    stopped[k]=false
    tick(k)
    stopped={}
    local calls=0
    setmetatable(stopped,{__index=function(_,key) assert(key==k) calls=calls+1 return true end})
    tick(k)
    assert(calls==1 and seen==193)
    setmetatable(stopped,nil)
    tick(k)
    assert(seen==194)
    local function args(a,b,c) return a==b and b==c end
    for i=1,128 do assert(args(k,k,k)) end
    -- Exercise ordered iteration while the active element disappears.
    local objects,live={},{}
    for i=1,35 do objects[i]={id=i} live[objects[i]]=i end
    local function visit(t,delete)
        local total,n=0,0
        for k,v in pairs(t) do
            assert(k.id==v)
            total=total+v
            n=n+1
            if delete then t[k]=nil end
        end
        return total,n
    end
    for i=1,128 do
        local total,n=visit(live,false)
        assert(total==630 and n==35)
    end
    for i=2,34,2 do live[objects[i]]=nil end
    local total,n=visit(live,true)
    assert(n==18 and total==324 and next(live)==nil)
    print("GATE OK")
end

return sum+final
