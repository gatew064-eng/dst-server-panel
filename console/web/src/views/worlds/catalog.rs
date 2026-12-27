//! Values are DST override keys. An absent value always inherits the current
//! preset. The two worlds can use different keys for similar controls.
pub(super) type Choices = &'static [(&'static str, &'static str)];
// The third field is the actual game texture from map/customize.lua. The
// atlas prefix distinguishes worldgen (g) from worldsettings (s).
pub(super) type Entry = (&'static str, &'static str, &'static str, Choices);
pub(super) struct Group {
    pub tab: usize,
    pub scope: u8,
    pub generation: bool,
    pub title: &'static str,
    pub items: &'static [Entry],
}
const BOTH: u8 = 3;
const SURFACE: u8 = 1;
const CAVE: u8 = 2;
const SIZE: Choices = &[
    ("small", "小"),
    ("medium", "中"),
    ("default", "大"),
    ("huge", "巨大"),
];
const BRANCH: Choices = &[
    ("never", "无"),
    ("least", "最少"),
    ("default", "默认"),
    ("most", "最多"),
    ("random", "随机"),
];
const LOOP: Choices = &[("never", "无"), ("default", "默认"), ("always", "总是")];
const ROADS: Choices = &[("never", "无"), ("default", "默认")];
const START: Choices = &[("default", "默认"), ("plus", "加强"), ("darkness", "黑暗")];
const START_SEASON: Choices = &[
    ("default", "秋季"),
    ("winter", "冬季"),
    ("spring", "春季"),
    ("summer", "夏季"),
    ("autumn|spring", "春秋随机"),
    ("winter|summer", "冬夏随机"),
    ("autumn|winter|spring|summer", "随机"),
];
const SEASON: Choices = &[
    ("noseason", "无"),
    ("veryshortseason", "极短"),
    ("shortseason", "短"),
    ("default", "默认"),
    ("longseason", "长"),
    ("verylongseason", "极长"),
    ("random", "随机"),
];
const DAY: Choices = &[
    ("default", "默认"),
    ("longday", "长白天"),
    ("longdusk", "长黄昏"),
    ("longnight", "长夜晚"),
    ("noday", "无白天"),
    ("nodusk", "无黄昏"),
    ("nonight", "无夜晚"),
    ("onlyday", "永昼"),
    ("onlydusk", "永暮"),
    ("onlynight", "永夜"),
];
const COUNT: Choices = &[
    ("never", "无"),
    ("rare", "极少"),
    ("uncommon", "较少"),
    ("default", "默认"),
    ("often", "较多"),
    ("mostly", "很多"),
    ("always", "大量"),
    ("insane", "极多"),
];
const WALRUS: Choices = &[
    ("never", "无"),
    ("default", "默认"),
    ("often", "较多"),
    ("mostly", "很多"),
    ("always", "大量"),
    ("insane", "极多"),
];
const RATE: Choices = &[
    ("never", "无"),
    ("rare", "较少"),
    ("default", "默认"),
    ("often", "较多"),
    ("always", "大量"),
];
const SPEED: Choices = &[
    ("never", "无"),
    ("veryslow", "很慢"),
    ("slow", "较慢"),
    ("default", "默认"),
    ("fast", "较快"),
    ("veryfast", "很快"),
];
const STONE: Choices = &[
    ("none", "无"),
    ("few", "缓慢"),
    ("default", "默认"),
    ("many", "快速"),
    ("max", "极快"),
];
const SWITCH: Choices = &[("none", "关闭"), ("always", "开启")];
const TOGGLE: Choices = &[("never", "关闭"), ("default", "默认")];
const AUTO: Choices = &[("never", "关闭"), ("default", "自动"), ("always", "开启")];
const ATRIUM: Choices = &[
    ("veryslow", "很慢"),
    ("slow", "慢"),
    ("default", "默认"),
    ("fast", "快"),
    ("veryfast", "很快"),
];
const LETHAL: Choices = &[("nonlethal", "不致命"), ("default", "默认")];
const HURT: Choices = &[("always", "较少"), ("none", "默认"), ("more", "较多")];
const GHOST: Choices = &[("none", "重生"), ("always", "变鬼")];
const DEATH: Choices = &[
    ("none", "关闭"),
    ("slow", "缓慢"),
    ("default", "默认"),
    ("fast", "快速"),
    ("always", "立即"),
];
const SPOT: Choices = &[("fixed", "传送门"), ("scatter", "随机")];
const DROP: Choices = &[("default", "默认"), ("always", "全部")];
const EQUIP: Choices = &[
    ("none", "从不"),
    ("20", "第20天"),
    ("15", "第15天"),
    ("default", "第10天"),
    ("5", "第5天"),
    ("0", "总是"),
];
const EVENT: Choices = &[("default", "默认"), ("enabled", "开启")];

#[rustfmt::skip]
pub(super) const GROUPS:&[Group]=&[
    Group { tab: 1, scope: BOTH, generation: true, title: "地图布局", items: &[
        ("world_size", "世界大小", "g/world_size", SIZE),
        ("branching", "分支", "g/world_branching", BRANCH),
        ("loop", "环路", "g/world_loop", LOOP),
        ("touchstone", "试金石", "g/touchstone", COUNT),
        ("boons", "遗迹与遗物", "g/skeletons", COUNT),
    ]},
    Group { tab: 1, scope: SURFACE, generation: true, title: "探索地面", items: &[
        ("roads", "道路", "g/roads", ROADS),
        ("start_location", "出生地点", "g/world_start", START),
        ("terrariumchest", "玻璃盒宝箱", "g/terrarium", TOGGLE),
        ("stageplays", "舞台剧", "g/stageplays", TOGGLE),
        ("junkyard", "废品场", "g/junkyard", TOGGLE),
        ("moon_fissure", "月岛裂隙", "g/moon_fissure", COUNT),
    ]},
    Group { tab: 1, scope: CAVE, generation: true, title: "地下地貌", items: &[
        ("cavelight", "洞穴天窗", "g/cavelight", SPEED),
        ("cave_ponds", "洞穴池塘", "g/ponds", COUNT),
        ("fissure", "梦魇裂隙", "g/fissure", COUNT),
        ("tree_rock", "石树", "g/tree_rock", COUNT),
    ]},
    Group { tab: 2, scope: SURFACE, generation: true, title: "世界开局", items: &[
        ("season_start", "起始季节", "g/season_start", START_SEASON),
    ]},
    Group { tab: 2, scope: SURFACE, generation: false, title: "四季与昼夜", items: &[
        ("day", "昼夜长短", "s/day", DAY),
        ("autumn", "秋季长度", "s/autumn", SEASON),
        ("winter", "冬季长度", "s/winter", SEASON),
        ("spring", "春季长度", "s/spring", SEASON),
        ("summer", "夏季长度", "s/summer", SEASON),
    ]},
    Group { tab: 2, scope: BOTH, generation: false, title: "自然现象", items: &[
        ("weather", "降雨频率", "s/rain", RATE),
    ]},
    Group { tab: 2, scope: SURFACE, generation: false, title: "地面天气与灾害", items: &[
        ("lightning", "雷电", "s/lightning", RATE),
        ("frograin", "青蛙雨", "s/frog_rain", RATE),
        ("wildfires", "自燃", "s/smoke", RATE),
        ("meteorshowers", "流星雨", "s/meteor", RATE),
        ("petrification", "森林石化", "s/petrified_tree", STONE),
        ("lunarhail_frequency", "月雹", "s/lunar_hail", RATE),
    ]},
    Group { tab: 2, scope: CAVE, generation: false, title: "地下灾害", items: &[
        ("earthquakes", "地震", "s/earthquakes", RATE),
        ("acidrain_enabled", "酸雨", "s/acid_rain", SWITCH),
    ]},
    Group { tab: 3, scope: BOTH, generation: true, title: "基础资源", items: &[
        ("grass", "草丛", "g/grass", COUNT),
        ("sapling", "树苗", "g/sapling", COUNT),
        ("berrybush", "浆果丛", "g/berrybush", COUNT),
        ("trees", "树木", "g/trees", COUNT),
        ("flint", "燧石", "g/flint", COUNT),
        ("rock", "岩石", "g/rock", COUNT),
        ("reeds", "芦苇", "g/reeds", COUNT),
        ("mushroom", "蘑菇", "g/mushrooms", COUNT),
        ("marshbush", "荆棘丛", "g/marsh_bush", COUNT),
    ]},
    Group { tab: 3, scope: SURFACE, generation: true, title: "林地与海岸", items: &[
        ("flowers", "花朵", "g/flowers", COUNT),
        ("carrot", "胡萝卜", "g/carrot", COUNT),
        ("cactus", "仙人掌", "g/cactus", COUNT),
        ("tumbleweed", "风滚草", "g/tumbleweeds", COUNT),
        ("rock_ice", "冰川", "g/iceboulder", COUNT),
        ("ponds", "池塘", "g/ponds", COUNT),
        ("meteorspawner", "陨石区", "g/burntground", COUNT),
        ("palmconetree", "棕榈松果树", "g/palmconetree", COUNT),
        ("ocean_bullkelp", "海带", "g/ocean_bullkelp", COUNT),
        ("moon_tree", "月树", "g/moon_tree", COUNT),
        ("moon_berrybush", "月岛浆果丛", "g/moon_berrybush", COUNT),
        ("moon_rock", "月岩", "g/moon_rock", COUNT),
    ]},
    Group { tab: 3, scope: CAVE, generation: true, title: "地下植物", items: &[
        ("mushtree", "蘑菇树", "g/mushtree", COUNT),
        ("flower_cave", "荧光花", "g/flower_cave", COUNT),
        ("fern", "蕨类植物", "g/fern", COUNT),
        ("wormlights", "荧光果", "g/wormlights", COUNT),
        ("banana", "洞穴香蕉", "g/banana", COUNT),
        ("lichen", "地衣", "g/lichen", COUNT),
    ]},
    Group { tab: 3, scope: BOTH, generation: false, title: "资源再生", items: &[
        ("regrowth", "资源再生", "s/regrowth", SPEED),
        ("evergreen_regrowth", "常青树再生", "s/evergreen", SPEED),
        ("twiggytrees_regrowth", "多枝树再生", "s/twiggytrees", SPEED),
        ("reeds_regrowth", "芦苇再生", "s/reeds", SPEED),
    ]},
    Group { tab: 3, scope: SURFACE, generation: false, title: "地面再生", items: &[
        ("flowers_regrowth", "花朵再生", "s/flowers", SPEED),
        ("deciduoustree_regrowth", "桦树再生", "s/deciduoustree", SPEED),
        ("carrots_regrowth", "胡萝卜再生", "s/carrots", SPEED),
        ("cactus_regrowth", "仙人掌再生", "s/cactus", SPEED),
        ("saltstack_regrowth", "盐堆再生", "s/saltstack", SPEED),
        ("moon_tree_regrowth", "月树再生", "s/moon_tree", SPEED),
    ]},
    Group { tab: 3, scope: CAVE, generation: false, title: "地下再生", items: &[
        ("flower_cave_regrowth", "荧光花再生", "s/flower_cave", SPEED),
        ("lightflier_flower_regrowth", "荧光花朵再生", "s/lightflier_flower", SPEED),
        ("mushtree_regrowth", "蘑菇树再生", "s/mushtree", SPEED),
        ("tree_rock_regrowth", "石树再生", "s/tree_rock", SPEED),
    ]},
    Group { tab: 4, scope: SURFACE, generation: true, title: "陆地动物", items: &[
        ("beefalo", "皮弗娄牛", "g/beefalo", COUNT),
        ("rabbits", "兔子", "g/rabbithole", COUNT),
        ("pigs", "猪人", "g/pighouse", COUNT),
        ("bees", "蜜蜂", "g/beehive", COUNT),
        ("catcoon", "浣猫", "g/catcoonden", COUNT),
        ("lightninggoat", "伏特羊", "g/lightning_goat", COUNT),
        ("buzzard", "秃鹫", "g/buzzard", COUNT),
        ("moles", "鼹鼠", "g/molehill", COUNT),
    ]},
    Group { tab: 4, scope: SURFACE, generation: true, title: "海洋生物", items: &[
        ("ocean_shoal", "鱼群", "g/ocean_shoal", COUNT),
        ("ocean_wobsterden", "龙虾巢", "g/ocean_wobsterden", COUNT),
        ("ocean_otterdens", "海獭窝", "g/ocean_otterdens", COUNT),
    ]},
    Group { tab: 4, scope: CAVE, generation: true, title: "洞穴生物", items: &[
        ("bunnymen", "兔人", "g/bunnyhutch", COUNT),
        ("rocky", "石虾", "g/rocky", COUNT),
        ("slurtles", "蜗牛巢", "g/slurtleden", COUNT),
        ("monkey", "穴居猴", "g/monkeybarrel", COUNT),
        ("slurper", "缀食者", "g/slurper", COUNT),
    ]},
    Group { tab: 4, scope: SURFACE, generation: false, title: "活动频率", items: &[
        ("birds", "鸟类", "s/birds", RATE),
        ("butterfly", "蝴蝶", "s/butterfly", RATE),
        ("perd", "火鸡", "s/perd", RATE),
        ("penguins", "企鹅", "s/pengull", RATE),
        ("beefaloheat", "牛群发情", "s/beefaloheat", RATE),
        ("bees_setting", "蜜蜂活动", "s/bees", RATE),
        ("frogs", "青蛙", "s/frogs", RATE),
        ("fishschools", "海鱼群", "s/fishschool", RATE),
        ("gnarwail", "一角鲸", "s/gnarwail", RATE),
    ]},
    Group { tab: 4, scope: CAVE, generation: false, title: "地下活动", items: &[
        ("lightfliers", "荧光飞虫", "s/lightfliers", RATE),
        ("dustmoths", "尘蛾", "s/dustmoths", RATE),
        ("snurtles", "蜗牛", "s/snurtles", RATE),
        ("mushgnome", "蘑菇地精", "s/mushgnome", RATE),
        ("rocky_setting", "石虾活动", "s/rock_lobsters", RATE),
        ("monkey_setting", "穴居猴活动", "s/monkeys", RATE),
    ]},
    Group { tab: 5, scope: BOTH, generation: true, title: "巢穴与守卫", items: &[
        ("spiders", "蜘蛛巢", "g/spiderden", COUNT),
        ("tentacles", "触手", "g/tentacles", COUNT),
        ("chess", "发条生物", "g/chess_monsters", COUNT),
    ]},
    Group { tab: 5, scope: SURFACE, generation: true, title: "地面巢穴", items: &[
        ("houndmound", "猎犬丘", "g/houndmound", COUNT),
        ("walrus", "海象营地", "g/mactuskcamp", WALRUS),
        ("angrybees", "杀人蜂巢", "g/wasphive", COUNT),
        ("tallbirds", "高脚鸟巢", "g/tallbirdnest", COUNT),
        ("merm", "鱼人屋", "g/mermhut", COUNT),
    ]},
    Group { tab: 5, scope: CAVE, generation: true, title: "地下巢穴", items: &[
        ("worms", "洞穴蠕虫", "g/worms", COUNT),
        ("cave_spiders", "洞穴蜘蛛", "g/cave_spiderden", COUNT),
        ("bats", "蝙蝠", "g/batcave", COUNT),
    ]},
    Group { tab: 5, scope: SURFACE, generation: false, title: "袭击与遭遇", items: &[
        ("hounds", "猎犬袭击", "s/houndattacks", RATE),
        ("winterhounds", "冰猎犬", "s/winterhounds", TOGGLE),
        ("summerhounds", "火猎犬", "s/summerhounds", TOGGLE),
        ("hunt", "狩猎足迹", "s/tracks", RATE),
        ("alternatehunt", "替代猎物", "s/alternatehunt", RATE),
        ("pirateraids", "海盗袭击", "s/pirateattacks", RATE),
        ("mosquitos", "蚊子", "s/mosquitos", RATE),
        ("sharks", "鲨鱼", "s/sharks", RATE),
    ]},
    Group { tab: 5, scope: CAVE, generation: false, title: "地下威胁", items: &[
        ("wormattacks", "蠕虫袭击", "s/wormattacks", RATE),
        ("wormattacks_boss", "巨型蠕虫袭击", "s/wormattacks_boss", RATE),
        ("nightmarecreatures", "梦魇生物", "s/nightmarecreatures", RATE),
        ("spider_hider", "洞穴蜘蛛活动", "s/spider_hider", RATE),
        ("spider_spitter", "喷吐蜘蛛", "s/spider_spitter", RATE),
        ("molebats", "裸鼹蝠", "s/molebats", RATE),
        ("itemmimics", "拟态物品", "s/itemmimics", RATE),
        ("chest_mimics", "拟态宝箱", "s/chest_mimics", RATE),
        ("gelblobs", "黏液团", "s/gelblob", RATE),
    ]},
    Group { tab: 5, scope: BOTH, generation: false, title: "生物活动", items: &[
        ("spiders_setting", "蜘蛛活动", "s/spiders", RATE),
        ("spider_warriors", "蜘蛛战士", "s/spider_warriors", TOGGLE),
        ("ghosts", "幽灵", "s/ghosts", RATE),
        ("bats_setting", "蝙蝠活动", "s/bats", RATE),
        ("spiderqueen", "蜘蛛女王", "s/spiderqueen", RATE),
        ("liefs", "树人守卫", "s/liefs", RATE),
    ]},
    Group { tab: 5, scope: SURFACE, generation: false, title: "首领", items: &[
        ("deerclops", "独眼巨鹿", "s/deerclops", RATE),
        ("bearger", "熊獾", "s/bearger", RATE),
        ("goosemoose", "麋鹿鹅", "s/goosemoose", RATE),
        ("dragonfly", "龙蝇", "s/dragonfly", RATE),
        ("beequeen", "蜂后", "s/beequeen", RATE),
        ("antliontribute", "蚁狮进贡", "s/antlion_tribute", RATE),
        ("klaus", "克劳斯", "s/klaus", RATE),
        ("crabking", "帝王蟹", "s/crabking", RATE),
        ("malbatross", "邪天翁", "s/malbatross", RATE),
        ("eyeofterror", "恐怖之眼", "s/eyeofterror", RATE),
        ("daywalker2", "拾荒疯猪", "s/daywalker2", RATE),
        ("sharkboi", "大霜鲨", "s/sharkboi", RATE),
    ]},
    Group { tab: 5, scope: CAVE, generation: false, title: "地下首领", items: &[
        ("toadstool", "毒菌蟾蜍", "s/toadstool", RATE),
        ("daywalker", "梦魇疯猪", "s/daywalker", RATE),
        ("bat_boss", "蝙蝠首领", "s/bat_boss", RATE),
        ("rocky_boss", "石虾首领", "s/rocky_boss", RATE),
    ]},
    Group { tab: 6, scope: SURFACE, generation: false, title: "生存与重生", items: &[
        ("spawnmode", "出生方式", "s/spawnmode", SPOT),
        ("spawnprotection", "出生保护", "s/spawnprotection", AUTO),
        ("ghostenabled", "死亡方式", "s/ghostenabled", GHOST),
        ("portalresurection", "传送门复活", "s/portalresurection", SWITCH),
        ("ghostsanitydrain", "鬼魂理智损耗", "s/ghostsanitydrain", SWITCH),
        ("healthpenalty", "复活惩罚", "s/healthpenalty", SWITCH),
        ("resettime", "世界重置计时", "s/resettime", DEATH),
        ("dropeverythingondespawn", "退出掉落", "s/dropeverythingondespawn", DROP),
        ("lessdamagetaken", "受到的伤害", "s/lessdamagetaken", HURT),
        ("hunger", "饥饿伤害", "s/hunger", LETHAL),
        ("darkness", "黑暗伤害", "s/darkness", LETHAL),
        ("temperaturedamage", "温度伤害", "s/temperaturedamage", LETHAL),
        ("extrastartingitems", "额外初始物品", "s/extrastartingitems", EQUIP),
        ("seasonalstartingitems", "季节初始物品", "s/seasonalstartingitems", TOGGLE),
        ("basicresource_regrowth", "基础资源再生", "s/basicresource_regrowth", SWITCH),
    ]},
    Group { tab: 6, scope: SURFACE, generation: false, title: "月亮与暗影", items: &[
        ("rifts_enabled", "月亮裂隙", "s/lunarrift_portal", AUTO),
        ("rifts_frequency", "裂隙频率", "s/lunarrift_portal", RATE),
        ("lunarthrall_plants", "亮茄孢子", "s/lunarthrall_plant", RATE),
        ("shadowcreatures", "暗影生物", "s/shadowcreatures", RATE),
        ("brightmarecreatures", "月灵", "s/brightmarecreatures", RATE),
        ("krampus", "坎普斯", "s/krampus", RATE),
    ]},
    Group { tab: 6, scope: SURFACE, generation: false, title: "节日活动", items: &[
        ("hallowed_nights", "万圣夜", "s/hallowednights", EVENT),
        ("winters_feast", "冬季盛宴", "s/wintersfeast", EVENT),
        ("crow_carnival", "仲夏鸦年华", "s/crowcarnival", EVENT),
    ]},
    Group { tab: 6, scope: CAVE, generation: false, title: "遗迹与裂隙", items: &[
        ("atriumgate", "远古大门冷却", "s/atriumgate", ATRIUM),
        ("rifts_enabled_cave", "暗影裂隙", "s/shadowrift_portal", AUTO),
        ("rifts_frequency_cave", "裂隙频率", "s/shadowrift_portal", RATE),
        ("shadowthrall_parasites", "暗影寄生体", "s/shadowthrall_parasite", RATE),
        ("ink_blights", "墨荒", "s/ink_blights", RATE),
    ]},
];
