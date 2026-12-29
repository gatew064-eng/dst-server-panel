-- SPDX-License-Identifier: MIT
local weak=setmetatable({},{__mode="v"})
local live={}
local function make(i)
 local t={i,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16}
 if i%11==0 then
  for k=17,46 do t[k]=i+k end
  t.name=i
 end
 return t
end
for frame=1,96 do
 for j=1,384 do
  local i=frame*384+j
  local t=make(i)
  if j==42 then live[frame]=t elseif j==99 then weak[frame]=t end
  if j%3==0 then
    local u={} u.a=i u.b=t u.c={i,true}
    if j==3 then live[frame+100]=u end
  end
 end
 tick()
end
collectgarbage("collect")
collectgarbage("collect")
for i=1,96 do
 local n=i*384+42
 assert(live[i][1]==n and live[i][16]==16 and weak[i]==nil)
 if n%11==0 then assert(live[i][46]==n+46 and live[i].name==n) end
 assert(live[i+100].b[1]==i*384+3)
end
print("LIVE survivors=192 weak=96 ticks=96")
