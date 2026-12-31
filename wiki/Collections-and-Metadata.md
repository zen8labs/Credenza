- [Kinds of collections](#kinds-of-collections)
- [Your own collections](#your-own-collections)
- [Changing titles, covers and details](#changing-titles-covers-and-details)
- [Online metadata](#online-metadata)
- [Describing a collection with files](#describing-a-collection-with-files)

## Kinds of collections

Credenza makes a collection for each console, show, artist, album, comic series, playlist and folder of photos, one for all movies, and one for the favorites on each tab. You can add your own, and mix all types of content in them.

![Consoles on the home screen](images/consoles.webp)

## Your own collections

There are two kinds:

- **Picked by hand:** press **Select** on any item or collection, choose **Add to collection**, then **New collection**. A collection can contain others.
- **Filled by a filter:** press **Y** to open the filter, choose for example a genre and a decade, then **Save as collection**. New items that match are added by themselves.

The menu of a collection chooses where it appears: in a tab, on Home as a card, or on Home as a shelf of its own. The shelves on Home are arranged in **Settings › Interface › Home shelves**.

**Hide**, in the menu of an item, takes it out of the library without deleting it. **Settings › Library › Hidden items** brings it back.

## Changing titles, covers and details

Press **Select** on an item or a collection and open **Details**. You can change the title, year, genre, description, cover, background and more. Your files are not changed, and **As found** undoes a change.

For each value, the first of these counts:

1. what you enter under **Details**
2. files next to your content: `.nfo`, `gamelist.xml`, `ComicInfo.xml`, tags, [`info.xml`](#describing-a-collection-with-files)
3. for consoles, the description and artwork that come with Credenza
4. online services, for whatever is still missing

## Online metadata

It is off by default. Turn it on in **Settings › Library › Online metadata**.

| Content | Service | Key needed |
|---|---|---|
| Games | [libretro](https://github.com/libretro/libretro-database): details and covers | |
| Games | [RAWG](https://rawg.io/apidocs): ratings | Yes |
| Movies | [TMDB](https://www.themoviedb.org/settings/api) | Yes |
| Shows | [TVmaze](https://www.tvmaze.com) | |
| Music | [MusicBrainz](https://musicbrainz.org) and the [Cover Art Archive](https://coverartarchive.org) | |
| Comics | [Comic Vine](https://comicvine.gamespot.com/api/) | Yes |

Get a key from the website of the service, and enter it on the same page. With [the command line](Command-Line#settings) you can paste it: `credenza config set key.tmdb < key.txt`.

- **What is sent:** titles, names and years from your library, to the service for that content. No files, and nothing about you.
- **Wrong match?** Open the menu of the item, choose **Online match**, and pick the right one, search for another title, or choose **None of these**.

This product uses the TMDB API but is not endorsed or certified by TMDB.

## Describing a collection with files

You can put a description and artwork into the folder of a collection. They stay with your library when you copy it to another computer.

```
ROMs/snes/
├── info.xml
├── cover.png
├── fanart.jpg
└── Super Game (USA).sfc
```

Every file is optional. `info.xml` can have any of these, `year` and `publisher` only for consoles:

```xml
<?xml version="1.0" encoding="UTF-8"?>
<info>
  <title>Super Nintendo</title>
  <description>Sixteen bits, and two more buttons on the shoulders.</description>
  <year>1990</year>
  <publisher>Nintendo</publisher>
</info>
```

| Image (`.jpg`, `.jpeg`, `.png`) | Names, the first one found |
|---|---|
| Cover | `poster`, `cover`, `folder`, `thumb` |
| Background | `fanart`, `backdrop`, `background` |

| Collection | Folder |
|---|---|
| Console | The folder of the console, such as `ROMs/snes` |
| All movies | `Movies` or `Films`. A folder with another name needs an `info.xml`, must contain only movies, and has to be a library folder or directly inside one |
| Show | The folder of the show, above its seasons |
| Artist | The folder with only that artist, such as `Music/Queen` |
| Album | The folder with its tracks, or with its `CD1` and `CD2` |
| Comic series | The folder with its comics, if all are of that series |
| Playlist | Next to the playlist, by its name: `Evening.xml`, `Evening.jpg` and `Evening-fanart.jpg` for `Evening.m3u` |

- A show can also have a `tvshow.nfo`. `info.xml` counts before it.
- An artist keeps the name from the tags, whatever `title` says.
- Your own collections have no folder. Change them under **Details**.

Scan the library again after changing a file.
