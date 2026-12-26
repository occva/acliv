import { defineConfig } from 'vite'
import { svelte } from '@sveltejs/vite-plugin-svelte'
import tailwindcss from '@tailwindcss/vite'
import packageJson from './package.json'

// https://vitejs.dev/config/
export default defineConfig({
    plugins: [svelte(), tailwindcss()],
    base: './',
    define: {
        'import.meta.env.VITE_APP_VERSION': JSON.stringify(packageJson.version),
    },


    clearScreen: false,
    server: {
        port: 1420,
        strictPort: true,
    },
    build: {
        // Mermaid is lazy-loaded and remains a relatively large async chunk.
        chunkSizeWarningLimit: 650,
    },
})
