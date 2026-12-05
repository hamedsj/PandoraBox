import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import path from 'path'

export default defineConfig({
  plugins: [react()],
  // Relative asset paths so dist/index.html loads via file:// (Electron launcher)
  // Works equally well when served from http://localhost:7777
  base: './',
  resolve: {
    alias: {
      '@': path.resolve(__dirname, './src'),
    },
  },
  server: {
    proxy: {
      '/api': 'http://localhost:7777',
      '/ws': { target: 'ws://localhost:7777', ws: true },
    },
  },
  build: {
    rollupOptions: {
      output: {
        // Split the big, rarely-changing vendors into their own cacheable
        // chunks so the initial download (and the webview's cold-start parse)
        // is smaller than the former single ~624 KB-gz bundle.
        manualChunks: (id: string) => {
          if (!id.includes('node_modules')) return undefined
          if (id.includes('@codemirror') || id.includes('@uiw') || id.includes('codemirror')) return 'vendor-editor'
          if (id.includes('@xyflow') || id.includes('reactflow')) return 'vendor-flow'
          if (id.includes('react-router') || id.includes('react-dom') || id.includes('/react/') || id.includes('scheduler')) return 'vendor-react'
          if (id.includes('@tanstack')) return 'vendor-table'
          return 'vendor'
        },
      },
    },
  },
})
