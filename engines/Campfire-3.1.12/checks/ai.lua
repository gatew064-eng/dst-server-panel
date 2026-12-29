-- SPDX-License-Identifier: MIT
local root=assert(os.getenv("CAMPFIRE_SCRIPT_DIR"),"missing local game scripts")
local function source(name)
 local f=assert(io.open(root.."/"..name..".lua","rb"))
 local s=f:read("*a") f:close()
 assert(loadstring(s,"@"..name..".lua"))()
 package.loaded[name]=true
end
local now=100
GetTime=function()return now end
GetTick=function()return now end
GetTickTime=function()return 0.03125 end
source("class")
source("behaviourtree")
source("brain")
source("stategraph")
local function has(fn,n)
 for i=1,16 do
  local k,v=debug.getupvalue(fn,i)
  if k==n and type(v)=="function" then return 1 end
 end
 return 0
end
local treepath=has(BT.GetSleepTime,"_cf_tree")
local timerpath=has(BrainWrangler.Sleep,"_cf_timer")+has(StateGraphWrangler.Sleep,"_cf_timer")
local actor={}
for _,m in ipairs({BrainManager,SGManager}) do
 local sg=m==SGManager
 m.instances[actor]=m.updaters m.updaters[actor]=true
 for _,w in ipairs({0,.0625,.25,.0625,0}) do
  local t=now+(w==0 and 1 or math.floor(w/GetTickTime()))+(sg and 1 or 0)
  local old=m.instances[actor]
  m:Sleep(actor,w)
  assert(m.instances[actor]==m.tickwaiters[t] and m.tickwaiters[t][actor])
  assert(old==m.instances[actor] or not old[actor])
 end
end
local kids={}
for i=1,16 do kids[i]=BehaviourNode("x") end
local visited=0
kids[1].Visit=function(self) self.status=RUNNING visited=visited+1 end
local root=PriorityNode(kids,1,true)
local bt=BT(actor,root)
local function run(n)
 local sum=0
 for j=1,n do
  now=now+2
  kids[5].status=FAILED
  bt:Update()
  if root.idx~=1 or kids[5].status~=READY or kids[1].lastresult~=RUNNING then error("bad action") end
  if bt:GetSleepTime()==0 then sum=sum+1 end
 end
 return sum
end
assert(run(512)==512)
local elapsed={}
local sum=0
for i=1,5 do
 local start=clock_us()
 sum=sum+run(2400)
 elapsed[i]=string.format("%.0f",clock_us()-start)
end
assert(sum==12000 and visited==12512)
local order=""
kids[4].Reset=function(self) order=order.."a" BehaviourNode.Reset(self) end
kids[9].Reset=function(self) order=order.."b" BehaviourNode.Reset(self) end
-- PriorityNode.Visit resets two siblings, then Step visits them both again.
assert(run(1)==1 and order=="abab", "callback order "..order)
bt:ForceUpdate() assert(bt:GetSleepTime()==0)
print(string.format("AI native_hooks=%d/%d calls=%d order=%s us=%s",treepath,timerpath,visited,order,table.concat(elapsed,",")))

-- Exercise the general traversal after warming the flat sibling path.
-- The reset of an already-ready parent must leave its children untouched.
local child=BehaviourNode("child")
local group=BehaviourNode("group",{child})
local normal=BehaviourNode("normal")
local mixed=BehaviourNode("root",{group,normal})
mixed.Visit=function(self) self.status=RUNNING end
local alt=BT(actor,mixed)
for j=1,96 do
 group.status=(j%2==0) and FAILED or READY
 child.status=SUCCESS
 normal.status=FAILED
 alt:Update()
 assert(child.lastresult==SUCCESS and group.status==READY and normal.status==READY)
 assert(child.status==((j%2==0) and READY or SUCCESS))
end
local callbacks=0
normal.Step=function(self) callbacks=callbacks+1 BehaviourNode.Step(self) end
alt:Update()
assert(callbacks==1)
print("NESTED ordered")
