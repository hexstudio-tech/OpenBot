import tailwind from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

export default defineConfig({
  plugins: [react(), tailwind()],
  // development only: cargo run in one terminal, npm run dev in another
  server: {
    proxy: {
      '/api': { target: 'http://127.0.0.1:7777', ws: true },
      '/media': 'http://127.0.0.1:7777',
    },
  },
})
