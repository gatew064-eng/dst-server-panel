-- Optional offline probe: supply your own trusted "return {...}" table.
-- Run via the optional dofile hook in workload.lua. No mod data is bundled.
local function gc()
    collectgarbage("collect")
    collectgarbage("collect")
end
local function verify(root)
    local seen={}
    local entries,bytes,order=0,0,0
    local function note(s)
        bytes=bytes+#s
        order=(order*65599+#s*257+(s:byte(1) or 0))%2147483647
    end
    local function walk(t)
        if seen[t] then return end
        seen[t]=true
        for k,v in pairs(t) do
            entries=entries+1
            if type(k)=="string" then note(k) end
            if type(v)=="string" then note(v) end
            if type(v)=="table" then walk(v) end
        end
    end
    walk(root)
    return entries,bytes,order
end
gc()
sample("data_empty")
local load=assert(loadfile("data.lua"))
setfenv(load,{})
local root=load()
load=nil
assert(type(root)=="table")
local n,b,o=verify(root)
assert(n>0)
gc()
sample("data_live")
local n2,b2,o2=verify(root)
assert(n==n2 and b==b2 and o==o2)
print("data_entries",n,"bytes",b,"order",o)
root=nil
gc()
sample("data_released")

-- Compare identical keys in a normal literal and in a large data chunk.
local rows=assert(loadstring("return {"..string.rep("{alpha='x',beta=2,gamma=true},",640).."}"))()
local a,b=rows[639],rows[640]
local ref={alpha='x',beta=2,gamma=true}
local function keys(t)
    local r={}
    for k in pairs(t) do r[#r+1]=tostring(k) end
    return table.concat(r,"/")
end
assert(a~=b and keys(ref)==keys(a))
for _,t in ipairs{a,ref} do
    t.alpha='y'
    t.beta=nil
    t.extra=7
    t[1]=false
end
gc()
assert(keys(ref)==keys(a) and a[1]==false and a.alpha=="y" and a.beta==nil)
assert(b.alpha=="x" and b.beta==2 and b.gamma==true)
setmetatable(b,{__index={extra=9}})
assert(b.extra==9)
local wide=assert(loadstring("return {"..string.rep(
    "{a=1,b=2,c=3,d=4,e=5,f=6,g=7,h=8,i=9,j=10},",320).."}"))()
local normal={a=1,b=2,c=3,d=4,e=5,f=6,g=7,h=8,i=9,j=10}
assert(keys(wide[320])==keys(normal))
wide[320].h=88
wide[320].extra="new"
wide[320][2]=true
normal.h=88
normal.extra="new"
normal[2]=true
gc()
assert(keys(wide[320])==keys(normal) and wide[319].h==8 and wide[320].h==88)
sample("records_checked")

-- Optional, unchanged external data files. Retain the returned tables
-- together, without retaining the loader functions. Do not load modmain.
do
    local paths={}
    for i=1,32 do
        local path="extra-"..i..".lua"
        local f=io.open(path,"rb")
        if not f then break end
        f:close()
        paths[i]=path
    end
    if #paths>0 then
        local tables={}
        gc()
        sample("extra_empty")
        for i,path in ipairs(paths) do
            local loader=assert(loadfile(path))
            setfenv(loader,{})
            tables[i]=loader()
            assert(type(tables[i])=="table")
        end
        local rows,bytes,order=verify(tables)
        gc()
        sample("extra_live")
        local rr,bb,oo=verify(tables)
        assert(rows==rr and bytes==bb and order==oo)
        print("extra_entries",rows,"bytes",bytes,"order",order,"files",#paths)
    end
end

-- Optional, trusted, offline configuration scripts. No game, file,
-- package, network or process APIs are passed into their environments.
do
    local files={}
    for i=1,16 do
        local path="options-"..i..".lua"
        local f=io.open(path,"rb")
        if not f then break end
        f:close()
        files[i]=path
    end
    if #files>0 then
        local function options(path)
            local env={locale="zh", ipairs=ipairs, pairs=pairs, next=next,
                type=type, select=select, tostring=tostring, tonumber=tonumber,
                assert=assert, unpack=unpack, math=math, string=string, table=table}
            local loader=assert(loadfile(path))
            setfenv(loader,env)
            loader()
            return assert(env.configuration_options)
        end
        local out={}
        gc()
        sample("options_empty")
        for i,path in ipairs(files) do out[i]=options(path) end
        local a,b,c=verify(out)
        gc()
        sample("options_live")
        local x,y,z=verify(out)
        assert(x==a and y==b and z==c)
        print("options_entries",a,"bytes",b,"order",c,"files",#files)
    end
end

-- Keep compiled entry points rooted, including their child prototypes.
-- loadfile only. No mod entry point is invoked in this phase.
do
    local paths={}
    for i=1,1024 do
        local p="code-"..i..".lua"
        local f=io.open(p,"rb")
        if not f then break end
        f:close()
        paths[#paths+1]=p
    end
    if #paths>0 then
        local functions={}
        local rejected=0
        gc()
        sample("code_empty")
        for i,p in ipairs(paths) do
            local fn=loadfile(p)
            if fn then functions[#functions+1]=fn else rejected=rejected+1 end
        end
        gc()
        sample("code_live")
        print("code_entries",#functions,"rejected",rejected)
        for i,fn in ipairs(functions) do assert(type(fn)=="function") end
    end
end
