# mjvm : une JVM compacte, écrite de zéro

Environ 1 500 lignes de C (denses), sans dépendance. Un seul binaire d'environ 350 Ko, bibliothèque Java comprise (compressée).

    make                                  # construit out/mjvm
    javac MonProg.java
    out/mjvm -cp . MonProg
    out/mjvm -jar app.jar

Options : `-cp a:b`, `-Xint` (sans JIT), `-Xmx512m`, `-verbose:gc`.
Autres cibles : `make test`, `make fuzz`, `make bench`, `make wasm`.

## Comment ça marche

| Fichier | Rôle |
|---|---|
| `src/class.c` | lit les .class, dispose les champs, construit les vtables |
| `src/translate.c` | bytecode à pile -> code à registres ; lambdas |
| `src/interp.c` | interpréteur, exceptions, threads verts |
| `src/jit.c` | code machine x86-64 : vivacité, coloration de registres, intégration des petites méthodes |
| `src/zip.c` | DEFLATE, .jar, lib embarquée |
| `src/heap.c` | tas et ramasse-miettes (marquage, balayage paresseux) |
| `src/native.c` | méthodes natives |
| `lib/` | java.lang, java.util, streams, java.util.concurrent |

Idée centrale : les cadres d'appel Java vivent sur une pile à part, jamais sur la pile C.
Le JIT peut donc rendre la main à l'interpréteur à n'importe quelle instruction, et changer de thread revient à changer de pointeur.

## Limites

- JIT : Linux x86-64 uniquement. Ailleurs, et en WebAssembly, interpréteur seul.
- Threads verts : ils alternent sur un seul coeur, pas de calcul parallèle.
- Bibliothèque réduite : pas de réseau, réflexion, BigInteger/BigDecimal, java.time, ni expressions régulières complètes (`split` gère les cas simples).
- `TreeMap.headMap/tailMap/subMap` renvoient des copies, pas des vues.
- Pas de vérificateur de bytecode : ne pas exécuter de .class non fiables.
- Fichiers : lecture en flux et `File` / `Path` seulement pour l'instant ; écriture, `Files`, BigInteger, regex et réseau en cours.

## Performances

Millisecondes, `make bench`, Linux x86-64, comparé à HotSpot (Java 21) :

| Test | mjvm | HotSpot |
|---|---|---|
| fib(38) | 147 | 122 |
| crible | 152 | 129 |
| nbody | 53 | 57 |
| mandelbrot | 79 | 75 |
| matrices | 39 | 26 |
| lcg % | 63 | 42 |
| arbres/GC | 69 | 72 |
| HashMap | 38 | 53 |
| chaînes | 49 | 62 |
| lambdas | 40 | 97 |
| tri | 171 | 211 |
| streams | 40 | 10 |

Une seule machine, temps de chauffe des deux JIT inclus : ordre de grandeur, pas un verdict.
