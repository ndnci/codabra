import { defineConfig } from 'vitepress';
import { getCliVersion } from './lib/cli-version';

const cliVersion = getCliVersion();

export default defineConfig({
  title: 'Codabra',
  description: 'Describe an application once, in YAML, and generate it in the language you choose',
  lang: 'en-US',
  base: '/codabra/',

  head: [
    ['link', { rel: 'icon', type: 'image/png', href: '/logo.png' }],
    ['meta', { name: 'og:type', content: 'website' }],
    ['meta', { name: 'og:title', content: 'Codabra' }],
    [
      'meta',
      {
        name: 'og:description',
        content:
          'Describe an application once, in YAML, and generate it in the language you choose',
      },
    ],
    ['meta', { name: 'og:image', content: 'https://ndnci.github.io/codabra/logo.png' }],
  ],

  themeConfig: {
    logo: '/logo.png',
    siteTitle: 'Codabra',

    nav: [
      { text: 'Guide', link: '/getting-started/introduction' },
      { text: 'Specification', link: '/format/overview' },
      { text: 'CLI', link: '/cli/commands' },
      {
        text: `v${cliVersion}`,
        items: [
          { text: 'Changelog', link: 'https://github.com/ndnci/codabra/releases' },
          { text: 'Contributing', link: '/contributing/overview' },
        ],
      },
    ],

    sidebar: [
      {
        text: 'Getting Started',
        items: [
          { text: 'Introduction', link: '/getting-started/introduction' },
          { text: 'Installation', link: '/getting-started/installation' },
          { text: 'Quick Start', link: '/getting-started/quick-start' },
          { text: 'Desktop application', link: '/getting-started/desktop' },
        ],
      },
      {
        text: 'Specification',
        items: [
          { text: 'Overview', link: '/format/overview' },
          { text: 'Reference', link: '/format/reference' },
          { text: 'Generating', link: '/format/generate' },
          { text: 'Target packs', link: '/format/packs' },
          { text: 'Capabilities', link: '/format/capabilities' },
          { text: 'Migrating from 0.2', link: '/format/migrate' },
        ],
      },
      {
        text: 'CLI',
        items: [{ text: 'Commands', link: '/cli/commands' }],
      },
      {
        text: 'Deployment',
        items: [{ text: 'Docker', link: '/deployment/docker' }],
      },
      {
        text: 'Contributing',
        items: [{ text: 'Overview', link: '/contributing/overview' }],
      },
    ],

    editLink: {
      pattern: 'https://github.com/ndnci/codabra/edit/main/apps/docs/:path',
      text: 'Edit this page on GitHub',
    },

    socialLinks: [{ icon: 'github', link: 'https://github.com/ndnci/codabra' }],

    footer: {
      message: 'Released under the Elastic License 2.0.',
      copyright: `Copyright © 2024–present Ahliman HUSEYNOV`,
    },

    search: { provider: 'local' },
  },

  markdown: {
    theme: {
      light: 'github-light',
      dark: 'github-dark',
    },
  },
});
