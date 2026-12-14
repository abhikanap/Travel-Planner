/// <reference types="vitest/config" />
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import { rmSync } from 'node:fs';
import { resolve } from 'node:path';

const mock = process.env.VITE_MOCK === '1';

/** The MSW worker script is only needed in mock mode; keep it out of the real dist. */
const dropMockWorker = () => ({
  name: 'drop-mock-worker',
  apply: 'build' as const,
  closeBundle() {
    if (!mock) rmSync(resolve(import.meta.dirname, 'dist/mockServiceWorker.js'), { force: true });
  },
});

export default defineConfig({
  base: '/',
  plugins: [react(), dropMockWorker()],
  server: {
    port: 5173,
    // Mock mode imports the W01 contract examples from ../../contracts.
    fs: { allow: ['.', '../../contracts'] },
    proxy: {
      '/api': { target: 'http://127.0.0.1:8080', changeOrigin: false },
    },
  },
  build: { outDir: 'dist', sourcemap: false },
  test: {
    environment: 'jsdom',
    setupFiles: ['./src/test/setup.ts'],
    include: ['src/**/*.test.{ts,tsx}'],
  },
});
