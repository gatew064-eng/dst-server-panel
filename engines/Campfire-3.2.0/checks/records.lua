-- SPDX-License-Identifier: MIT
-- Synthetic records, with no workshop ID, seed save or network access.
local function text(i)
    local head = "record."..i..":"
    local length = 72 + (i*29)%1537
    return head..string.rep(string.char(65+i%26),length-#head)
end
local function make(i)
    local t
    if i%2==0 then
        t={a=i,b=i,c=i,d=i,e=i,f=i,g=i,h=i}
    else
        t={a=i,b=i}
    end
    for j=1,10 do t["attribute_"..i.."_"..j]=j+i end
    t.b=nil
    return t
end
local function order(t)
    local s={}
    for k in pairs(t) do s[#s+1]=k end
    return table.concat(s,"/")
end
local rows,lines={},{}
local function gc()
    collectgarbage("collect")
    collectgarbage("collect")
end
gc()
layout(rows,lines)
for i=1,4096 do rows[i]=make(i) end
local key=next(rows[17],"b")
local seen=order(rows[17])
gc()
layout(rows,lines)
assert(order(rows[17])==seen and next(rows[17],"b")==key)
for i=1,8192 do lines[i]=text(i) end
gc()
layout(rows,lines)
for i=1,4096 do
    local t=rows[i]
    assert(t.a==i and t.b==nil and t["attribute_"..i.."_7"]==i+7)
    local k="attribute_"..i.."_2"
    t[k]=nil
    t.extra=i+1
    t[1]=i
    assert(t[k]==nil and t.extra==i+1 and t[1]==i)
end
gc()
for i=1,8192 do assert(lines[i]==text(i)) end
rows,lines={},{}
gc()
layout(rows,lines)
-- Also cover detached storage big enough for both values and order.
for i=1,96 do
    local t={a=i,b=i,c=i,d=i,e=i,f=i,g=i,h=i}
    for j=1,5 do t["new_"..i.."_"..j]=j+i end
    rows[i]=t
end
local first=order(rows[57])
gc()
layout(rows,lines)
assert(order(rows[57])==first)
for i=1,96 do
    local t=rows[i]
    assert(t.h==i and t["new_"..i.."_3"]==i+3)
    t.changed=true
    assert(t.changed and t.c==i)
end
rows=nil
gc()
print("RECORDS OK")
