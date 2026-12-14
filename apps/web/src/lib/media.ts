/**
 * Project-authored illustrations keyed by place ID. The W01 day_row has no photo field, so images
 * are a client concern; any image that fails to load falls back to title + alt text (TP-09).
 */
export const PLACE_MEDIA: Record<string, { url: string; alt: string; credit: string }> = {
  'pl-museum-main': {
    url: '/media/places/pl-museum-main.svg',
    alt: 'Illustration of a museum facade with columns and a wide front staircase',
    credit: 'Project illustration',
  },
  'pl-lunch-veg': {
    url: '/media/places/pl-lunch-veg.svg',
    alt: 'Illustration of a vegetarian lunch: a grain bowl, salad and a glass of water',
    credit: 'Project illustration',
  },
};
