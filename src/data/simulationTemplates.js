export const SIMULATION_TEMPLATES = [
  {
    kind: "urgent",
    label: "紧急 / 限时",
    item: {
      type: "image",
      title: "限时补给｜今晚的通行码",
      summary: "岛主留了一张今晚有效的通行码，12 分钟后失效。点击复制后前往兑换。",
      content:
        "这是一条仅在你与岛之间生效的短讯。\n\n通行码：AURA-NIGHT-7742\n有效时间：12 分钟\n\n兑换后可以获得一晚的「深海电台」主题。记得在有效期内使用。",
      images: ["/mock/signal-note.svg"],
      urgent: true,
      timeLimited: true,
      expiresInMinutes: 12,
      copyText: "AURA-NIGHT-7742",
      copyLabel: "通行码",
      source: "Aura 实验室",
    },
  },
  {
    kind: "urgent",
    label: "紧急 / 兑换",
    item: {
      type: "image",
      title: "限时兑换码掉落",
      summary: "闪购纪念版兑换码 × 1，仅在本轮推送中有效。",
      content: "闪购纪念版兑换码已放入你的消息中心。\n\n它会在 25 分钟后失效。复制后前往「设置 → 账户 → 兑换」使用。",
      images: ["/mock/aurora-ticket.svg"],
      urgent: true,
      timeLimited: true,
      expiresInMinutes: 25,
      copyText: "AURA-FLASH-0912",
      copyLabel: "闪购码",
      source: "Aura 商店",
    },
  },
  {
    kind: "normal",
    label: "普通 / 图文",
    item: {
      type: "image",
      title: "今日岛报｜光落在正确的地方",
      summary: "一条关于留白、节奏与专注的短记，配一张海边设计手稿。",
      content:
        "今天的设计观察来自一张没有完成的海报。\n\n留白不是空，它是给注意力预留的座位。把通知做得更轻一点，反而让重要的信息更靠近人。\n\n—— Aura 设计组",
      images: ["/mock/design-notes.svg"],
      source: "Aura 岛报",
    },
  },
  {
    kind: "normal",
    label: "普通 / 视频",
    item: {
      type: "video",
      title: "今日片单：一段风经过岛屿",
      summary: "30 秒的影像练习，适合配一杯冰水观看。",
      content: "来自 Aura 影像实验室的日常练习。\n\n没有情节，没有对白，只有风和光在找自己的位置。",
      video: {
        url: "/mock/aura-motion.mp4",
        poster: "/mock/video-poster.svg",
      },
      source: "Aura 影像实验室",
    },
  },
  {
    kind: "normal",
    label: "普通 / 文本",
    item: {
      type: "text",
      title: "来自岛主的每日问候",
      summary: "今天也记得抬头看看天，顺便让眼睛休息二十秒。",
      content:
        "你已经在屏幕前待了有一会儿了。\n\n把肩膀放松，喝一口水，看看远处。岛不会走，消息也会在这里等你。\n\n—— 岛主",
      source: "岛主",
    },
  },
];
