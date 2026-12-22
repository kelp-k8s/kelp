import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

export default defineConfig({
  site: 'https://docs.kelp.to',
  integrations: [
    starlight({
      title: 'Kelp',
      description:
        'Many namespaces. One command. Bulk Kubernetes namespace management built on Helm.',
      logo: {
        src: './src/assets/kelp-logo.png',
        alt: 'Kelp',
      },
      favicon: '/favicon.png',
      customCss: ['./src/styles/custom.css'],
      defaultLocale: 'root',
      locales: {
        root: {
          label: 'English',
          lang: 'en',
        },
        tr: {
          label: 'Türkçe',
          lang: 'tr',
        },
        et: {
          label: 'Eesti',
          lang: 'et',
        },
      },
      social: [
        {
          icon: 'github',
          label: 'GitHub',
          href: 'https://github.com/kelp-k8s/kelp',
        },
      ],
      editLink: {
        baseUrl: 'https://github.com/kelp-k8s/kelp/edit/main/docs/',
      },
      sidebar: [
        {
          label: 'Getting Started',
          translations: {
            tr: 'Başlangıç',
            et: 'Alustamine',
          },
          items: [
            {
              label: 'Overview',
              slug: 'getting-started/overview',
              translations: { tr: 'Genel Bakış', et: 'Ülevaade' },
            },
            {
              label: 'Installation',
              slug: 'getting-started/installation',
              translations: { tr: 'Kurulum', et: 'Paigaldamine' },
            },
            {
              label: 'Quick Start',
              slug: 'getting-started/quick-start',
              translations: { tr: 'Hızlı Başlangıç', et: 'Kiirstart' },
            },
          ],
        },
        {
          label: 'Configuration',
          translations: {
            tr: 'Yapılandırma',
            et: 'Seadistamine',
          },
          items: [
            {
              label: 'kelp.yaml Reference',
              slug: 'configuration/kelp-yaml',
              translations: {
                tr: 'kelp.yaml Başvurusu',
                et: 'kelp.yaml viide',
              },
            },
          ],
        },
        {
          label: 'Interactive Mode',
          translations: {
            tr: 'İnteraktif Mod',
            et: 'Interaktiivne režiim',
          },
          items: [
            {
              label: 'Slash-Command Shell',
              slug: 'interactive/slash-shell',
              translations: {
                tr: 'Slash (/) Komut Kabuğu',
                et: 'Kaldkriipsukäskude kest',
              },
            },
          ],
        },
        {
          label: 'CLI Reference',
          translations: {
            tr: 'CLI Başvurusu',
            et: 'CLI viide',
          },
          items: [
            {
              label: 'Global Flags',
              slug: 'reference/global-flags',
              translations: { tr: 'Genel Bayraklar', et: 'Üldised lipud' },
            },
            {
              label: 'Commands',
              slug: 'reference/commands',
              translations: { tr: 'Komutlar', et: 'Käsud' },
            },
          ],
        },
        {
          label: 'Guides',
          translations: {
            tr: 'Rehberler',
            et: 'Juhendid',
          },
          items: [
            {
              label: 'Production & CI/CD Workflows',
              slug: 'guides/workflows',
              translations: {
                tr: 'Production & CI/CD Akışları',
                et: 'Tootmis- ja CI/CD-töövood',
              },
            },
          ],
        },
      ],
    }),
  ],
});
