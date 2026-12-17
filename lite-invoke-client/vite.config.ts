import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";
// @ts-expect-error type error without @types/node package
import process from "node:process";
const host = process.env.TAURI_DEV_HOST;

// https://vite.dev/config/
export default defineConfig(() => ({
  plugins: [vue()],

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. tell Vite to ignore watching `src-tauri`
      ignored: ["**/src-tauri/**"],
    },
  },
  build: {
    // 厂商块（naive-ui ~570KB / codemirror ~600KB）本就超过 500KB 默认阈值，属预期；
    // 阈值抬到 650KB 让告警只盯业务入口块（~116KB）的回归
    chunkSizeWarningLimit: 650,
    rolldownOptions: {
      output: {
        // 单包 1.29MB 按依赖拆三组厂商块（UI 库 / 编辑器 / 框架运行时），
        // 业务代码留在入口块；只影响分包，不改加载语义
        codeSplitting: {
          groups: [
            {
              name: "naive-ui",
              test: /node_modules[\\/](naive-ui|vueuc|@css-render|css-render|@juggle|evtd|seemly|treemate|vdirs|vooks|async-validator|date-fns|date-fns-tz|lodash|lodash-es)[\\/]/,
            },
            {
              name: "codemirror",
              test: /node_modules[\\/](codemirror|@codemirror|@lezer|vue-codemirror|style-mod|w3c-keyname|crelt|@marijn)[\\/]/,
            },
            {
              name: "vue",
              test: /node_modules[\\/](vue|@vue|pinia)[\\/]/,
            },
          ],
        },
      },
    },
  },
}));
