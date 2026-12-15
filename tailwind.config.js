/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{vue,js}"],
  darkMode: "class",
  theme: {
    extend: {
      colors: {
        ink: {
          950: "#060609",
          900: "#0a0a0f",
          850: "#0f0f16",
          800: "#14141d",
          700: "#1c1c28",
          600: "#282838",
          500: "#3a3a4d",
        },
        aura: {
          blue: "#8aa7ff",
          violet: "#bba2ff",
          mint: "#74f0d2",
          rose: "#ff8fae",
          amber: "#ffd37a",
        },
      },
      fontFamily: {
        sans: [
          "Inter",
          "SF Pro Display",
          "Segoe UI Variable Display",
          "Segoe UI",
          "PingFang SC",
          "Microsoft YaHei UI",
          "sans-serif",
        ],
        mono: ["SFMono-Regular", "Cascadia Code", "Consolas", "monospace"],
      },
      borderRadius: {
        island: "28px",
      },
      boxShadow: {
        island:
          "0 24px 70px -20px rgba(0,0,0,.85), 0 2px 0 0 rgba(255,255,255,.055) inset, 0 -1px 0 0 rgba(0,0,0,.8) inset",
        glow: "0 0 0 1px rgba(255,255,255,.06), 0 0 42px rgba(138,167,255,.18)",
      },
      keyframes: {
        breathe: {
          "0%, 100%": { opacity: ".5", transform: "scale(.92)" },
          "50%": { opacity: "1", transform: "scale(1.08)" },
        },
        "aurora-spin": {
          to: { transform: "rotate(360deg)" },
        },
        "slide-up": {
          from: { opacity: "0", transform: "translateY(10px) scale(.985)" },
          to: { opacity: "1", transform: "translateY(0) scale(1)" },
        },
        "soft-pulse": {
          "0%, 100%": { opacity: ".35" },
          "50%": { opacity: ".85" },
        },
        scan: {
          "0%": { transform: "translateX(-120%)" },
          "100%": { transform: "translateX(220%)" },
        },
      },
      animation: {
        breathe: "breathe 3.2s ease-in-out infinite",
        "aurora-spin": "aurora-spin 18s linear infinite",
        "slide-up": "slide-up .38s cubic-bezier(.22,1,.36,1)",
        "soft-pulse": "soft-pulse 2.4s ease-in-out infinite",
        scan: "scan 2.8s ease-in-out infinite",
      },
    },
  },
  plugins: [],
};
