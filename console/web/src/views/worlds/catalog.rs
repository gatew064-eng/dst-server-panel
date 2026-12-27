//! Values are DST override keys. An absent value always inherits the current
//! preset. The two worlds can use different keys for similar controls.
pub(super) type Choices = &'static [(&'static str, &'static str)];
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
        ("world_size", "世界大小", "map", SIZE),
        ("branching", "分支", "branch", BRANCH),
        ("loop", "环路", "loop", LOOP),
        ("touchstone", "试金石", "rune", COUNT),
        ("boons", "遗迹与遗物", "bones", COUNT),
    ]},
    Group { tab: 1, scope: SURFACE, generation: true, title: "探索地面", items: &[
        ("roads", "道路", "path", ROADS),
        ("start_location", "出生地点", "flag", START),
        ("terrariumchest", "玻璃盒宝箱", "chest", TOGGLE),
        ("stageplays", "舞台剧", "masks", TOGGLE),
        ("junkyard", "废品场", "gears", TOGGLE),
        ("moon_fissure", "月岛裂隙", "portal", COUNT),
    ]},
    Group { tab: 1, scope: CAVE, generation: true, title: "地下地貌", items: &[
        ("cavelight", "洞穴天窗", "skylight", SPEED),
        ("cave_ponds", "洞穴池塘", "pond", COUNT),
        ("fissure", "梦魇裂隙", "portal", COUNT),
        ("tree_rock", "石树", "stonewood", COUNT),
    ]},
    Group { tab: 2, scope: SURFACE, generation: true, title: "世界开局", items: &[
        ("season_start", "起始季节", "calendar", START_SEASON),
    ]},
    Group { tab: 2, scope: SURFACE, generation: false, title: "四季与昼夜", items: &[
        ("day", "昼夜长短", "day", DAY),
        ("autumn", "秋季长度", "autumn", SEASON),
        ("winter", "冬季长度", "snow", SEASON),
        ("spring", "春季长度", "spring", SEASON),
        ("summer", "夏季长度", "sun", SEASON),
    ]},
    Group { tab: 2, scope: BOTH, generation: false, title: "自然现象", items: &[
        ("weather", "降雨频率", "rain", RATE),
    ]},
    Group { tab: 2, scope: SURFACE, generation: false, title: "地面天气与灾害", items: &[
        ("lightning", "雷电", "storm", RATE),
        ("frograin", "青蛙雨", "frog", RATE),
        ("wildfires", "自燃", "fire", RATE),
        ("meteorshowers", "流星雨", "meteor", RATE),
        ("petrification", "森林石化", "stonewood", STONE),
        ("lunarhail_frequency", "月雹", "ice", RATE),
    ]},
    Group { tab: 2, scope: CAVE, generation: false, title: "地下灾害", items: &[
        ("earthquakes", "地震", "quake", RATE),
        ("acidrain_enabled", "酸雨", "acid", SWITCH),
    ]},
    Group { tab: 3, scope: BOTH, generation: true, title: "基础资源", items: &[
        ("grass", "草丛", "grass", COUNT),
        ("sapling", "树苗", "shoot", COUNT),
        ("berrybush", "浆果丛", "berry", COUNT),
        ("trees", "树木", "pine", COUNT),
        ("flint", "燧石", "flint", COUNT),
        ("rock", "岩石", "stone", COUNT),
        ("reeds", "芦苇", "reeds", COUNT),
        ("mushroom", "蘑菇", "mushroom", COUNT),
        ("marshbush", "荆棘丛", "thorn", COUNT),
    ]},
    Group { tab: 3, scope: SURFACE, generation: true, title: "林地与海岸", items: &[
        ("flowers", "花朵", "spring", COUNT),
        ("carrot", "胡萝卜", "carrot", COUNT),
        ("cactus", "仙人掌", "cactus", COUNT),
        ("tumbleweed", "风滚草", "tumble", COUNT),
        ("rock_ice", "冰川", "ice", COUNT),
        ("ponds", "池塘", "pond", COUNT),
        ("meteorspawner", "陨石区", "meteor", COUNT),
        ("palmconetree", "棕榈松果树", "palm", COUNT),
        ("ocean_bullkelp", "海带", "kelp", COUNT),
        ("moon_tree", "月树", "moonwood", COUNT),
        ("moon_berrybush", "月岛浆果丛", "berry", COUNT),
        ("moon_rock", "月岩", "moonstone", COUNT),
    ]},
    Group { tab: 3, scope: CAVE, generation: true, title: "地下植物", items: &[
        ("mushtree", "蘑菇树", "mushtree", COUNT),
        ("flower_cave", "荧光花", "bulb", COUNT),
        ("fern", "蕨类植物", "fern", COUNT),
        ("wormlights", "荧光果", "lightberry", COUNT),
        ("banana", "洞穴香蕉", "banana", COUNT),
        ("lichen", "地衣", "moss", COUNT),
    ]},
    Group { tab: 3, scope: BOTH, generation: false, title: "资源再生", items: &[
        ("regrowth", "资源再生", "sprout", SPEED),
        ("evergreen_regrowth", "常青树再生", "pine", SPEED),
        ("twiggytrees_regrowth", "多枝树再生", "twig", SPEED),
        ("reeds_regrowth", "芦苇再生", "reeds", SPEED),
    ]},
    Group { tab: 3, scope: SURFACE, generation: false, title: "地面再生", items: &[
        ("flowers_regrowth", "花朵再生", "spring", SPEED),
        ("deciduoustree_regrowth", "桦树再生", "autumn", SPEED),
        ("carrots_regrowth", "胡萝卜再生", "carrot", SPEED),
        ("cactus_regrowth", "仙人掌再生", "cactus", SPEED),
        ("saltstack_regrowth", "盐堆再生", "moonstone", SPEED),
        ("moon_tree_regrowth", "月树再生", "moonwood", SPEED),
    ]},
    Group { tab: 3, scope: CAVE, generation: false, title: "地下再生", items: &[
        ("flower_cave_regrowth", "荧光花再生", "bulb", SPEED),
        ("lightflier_flower_regrowth", "荧光花朵再生", "spark", SPEED),
        ("mushtree_regrowth", "蘑菇树再生", "mushtree", SPEED),
        ("tree_rock_regrowth", "石树再生", "stonewood", SPEED),
    ]},
    Group { tab: 4, scope: SURFACE, generation: true, title: "陆地动物", items: &[
        ("beefalo", "皮弗娄牛", "buffalo", COUNT),
        ("rabbits", "兔子", "hare", COUNT),
        ("pigs", "猪人", "pig", COUNT),
        ("bees", "蜜蜂", "bee", COUNT),
        ("catcoon", "浣猫", "cat", COUNT),
        ("lightninggoat", "伏特羊", "goat", COUNT),
        ("buzzard", "秃鹫", "vulture", COUNT),
        ("moles", "鼹鼠", "mole", COUNT),
    ]},
    Group { tab: 4, scope: SURFACE, generation: true, title: "海洋生物", items: &[
        ("ocean_shoal", "鱼群", "fish", COUNT),
        ("ocean_wobsterden", "龙虾巢", "lobster", COUNT),
        ("ocean_otterdens", "海獭窝", "otter", COUNT),
    ]},
    Group { tab: 4, scope: CAVE, generation: true, title: "洞穴生物", items: &[
        ("bunnymen", "兔人", "hare", COUNT),
        ("rocky", "石虾", "lobster", COUNT),
        ("slurtles", "蜗牛巢", "snail", COUNT),
        ("monkey", "穴居猴", "monkey", COUNT),
        ("slurper", "缀食者", "mouth", COUNT),
    ]},
    Group { tab: 4, scope: SURFACE, generation: false, title: "活动频率", items: &[
        ("birds", "鸟类", "bird", RATE),
        ("butterfly", "蝴蝶", "butterfly", RATE),
        ("perd", "火鸡", "turkey", RATE),
        ("penguins", "企鹅", "penguin", RATE),
        ("beefaloheat", "牛群发情", "buffalo", RATE),
        ("bees_setting", "蜜蜂活动", "bee", RATE),
        ("frogs", "青蛙", "frog", RATE),
        ("fishschools", "海鱼群", "fish", RATE),
        ("gnarwail", "一角鲸", "whale", RATE),
    ]},
    Group { tab: 4, scope: CAVE, generation: false, title: "地下活动", items: &[
        ("lightfliers", "荧光飞虫", "spark", RATE),
        ("dustmoths", "尘蛾", "butterfly", RATE),
        ("snurtles", "蜗牛", "snail", RATE),
        ("mushgnome", "蘑菇地精", "mushroom", RATE),
        ("rocky_setting", "石虾活动", "lobster", RATE),
        ("monkey_setting", "穴居猴活动", "monkey", RATE),
    ]},
    Group { tab: 5, scope: BOTH, generation: true, title: "巢穴与守卫", items: &[
        ("spiders", "蜘蛛巢", "spider", COUNT),
        ("tentacles", "触手", "tentacle", COUNT),
        ("chess", "发条生物", "gears", COUNT),
    ]},
    Group { tab: 5, scope: SURFACE, generation: true, title: "地面巢穴", items: &[
        ("houndmound", "猎犬丘", "bones", COUNT),
        ("walrus", "海象营地", "tent", WALRUS),
        ("angrybees", "杀人蜂巢", "hive", COUNT),
        ("tallbirds", "高脚鸟巢", "egg", COUNT),
        ("merm", "鱼人屋", "hut", COUNT),
    ]},
    Group { tab: 5, scope: CAVE, generation: true, title: "地下巢穴", items: &[
        ("worms", "洞穴蠕虫", "worm", COUNT),
        ("cave_spiders", "洞穴蜘蛛", "web", COUNT),
        ("bats", "蝙蝠", "bat", COUNT),
    ]},
    Group { tab: 5, scope: SURFACE, generation: false, title: "袭击与遭遇", items: &[
        ("hounds", "猎犬袭击", "hound", RATE),
        ("winterhounds", "冰猎犬", "snow", TOGGLE),
        ("summerhounds", "火猎犬", "fire", TOGGLE),
        ("hunt", "狩猎足迹", "paw", RATE),
        ("alternatehunt", "替代猎物", "claw", RATE),
        ("pirateraids", "海盗袭击", "sail", RATE),
        ("mosquitos", "蚊子", "swarm", RATE),
        ("sharks", "鲨鱼", "shark", RATE),
    ]},
    Group { tab: 5, scope: CAVE, generation: false, title: "地下威胁", items: &[
        ("wormattacks", "蠕虫袭击", "worm", RATE),
        ("wormattacks_boss", "巨型蠕虫袭击", "mouth", RATE),
        ("nightmarecreatures", "梦魇生物", "shadow", RATE),
        ("spider_hider", "洞穴蜘蛛活动", "web", RATE),
        ("spider_spitter", "喷吐蜘蛛", "spider", RATE),
        ("molebats", "裸鼹蝠", "bat", RATE),
        ("itemmimics", "拟态物品", "parcel", RATE),
        ("chest_mimics", "拟态宝箱", "chest", RATE),
        ("gelblobs", "黏液团", "slime", RATE),
    ]},
    Group { tab: 5, scope: BOTH, generation: false, title: "生物活动", items: &[
        ("spiders_setting", "蜘蛛活动", "spider", RATE),
        ("spider_warriors", "蜘蛛战士", "web", TOGGLE),
        ("ghosts", "幽灵", "ghost", RATE),
        ("bats_setting", "蝙蝠活动", "bat", RATE),
        ("spiderqueen", "蜘蛛女王", "crown", RATE),
        ("liefs", "树人守卫", "pine", RATE),
    ]},
    Group { tab: 5, scope: SURFACE, generation: false, title: "首领", items: &[
        ("deerclops", "独眼巨鹿", "antler", RATE),
        ("bearger", "熊獾", "bear", RATE),
        ("goosemoose", "麋鹿鹅", "egg", RATE),
        ("dragonfly", "龙蝇", "wing", RATE),
        ("beequeen", "蜂后", "hive", RATE),
        ("antliontribute", "蚁狮进贡", "sand", RATE),
        ("klaus", "克劳斯", "sack", RATE),
        ("crabking", "帝王蟹", "claw", RATE),
        ("malbatross", "邪天翁", "vulture", RATE),
        ("eyeofterror", "恐怖之眼", "eye", RATE),
        ("daywalker2", "拾荒疯猪", "pig", RATE),
        ("sharkboi", "大霜鲨", "shark", RATE),
    ]},
    Group { tab: 5, scope: CAVE, generation: false, title: "地下首领", items: &[
        ("toadstool", "毒菌蟾蜍", "frog", RATE),
        ("daywalker", "梦魇疯猪", "pig", RATE),
        ("bat_boss", "蝙蝠首领", "bat", RATE),
        ("rocky_boss", "石虾首领", "claw", RATE),
    ]},
    Group { tab: 6, scope: SURFACE, generation: false, title: "生存与重生", items: &[
        ("spawnmode", "出生方式", "flag", SPOT),
        ("spawnprotection", "出生保护", "shield", AUTO),
        ("ghostenabled", "死亡方式", "ghost", GHOST),
        ("portalresurection", "传送门复活", "portal", SWITCH),
        ("ghostsanitydrain", "鬼魂理智损耗", "brain", SWITCH),
        ("healthpenalty", "复活惩罚", "heart", SWITCH),
        ("resettime", "世界重置计时", "hourglass", DEATH),
        ("dropeverythingondespawn", "退出掉落", "pack", DROP),
        ("lessdamagetaken", "受到的伤害", "shield", HURT),
        ("hunger", "饥饿伤害", "food", LETHAL),
        ("darkness", "黑暗伤害", "night", LETHAL),
        ("temperaturedamage", "温度伤害", "temperature", LETHAL),
        ("extrastartingitems", "额外初始物品", "parcel", EQUIP),
        ("seasonalstartingitems", "季节初始物品", "sack", TOGGLE),
        ("basicresource_regrowth", "基础资源再生", "sprout", SWITCH),
    ]},
    Group { tab: 6, scope: SURFACE, generation: false, title: "月亮与暗影", items: &[
        ("rifts_enabled", "月亮裂隙", "portal", AUTO),
        ("rifts_frequency", "裂隙频率", "moonstone", RATE),
        ("lunarthrall_plants", "亮茄孢子", "lightberry", RATE),
        ("shadowcreatures", "暗影生物", "shadow", RATE),
        ("brightmarecreatures", "月灵", "spark", RATE),
        ("krampus", "坎普斯", "sack", RATE),
    ]},
    Group { tab: 6, scope: SURFACE, generation: false, title: "节日活动", items: &[
        ("hallowed_nights", "万圣夜", "pumpkin", EVENT),
        ("winters_feast", "冬季盛宴", "parcel", EVENT),
        ("crow_carnival", "仲夏鸦年华", "bird", EVENT),
    ]},
    Group { tab: 6, scope: CAVE, generation: false, title: "遗迹与裂隙", items: &[
        ("atriumgate", "远古大门冷却", "hourglass", ATRIUM),
        ("rifts_enabled_cave", "暗影裂隙", "portal", AUTO),
        ("rifts_frequency_cave", "裂隙频率", "shadow", RATE),
        ("shadowthrall_parasites", "暗影寄生体", "eye", RATE),
        ("ink_blights", "墨荒", "slime", RATE),
    ]},
];
