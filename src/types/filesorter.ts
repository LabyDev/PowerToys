import { FileEntryBase } from "./common";

/** File entry used in sorter (Rust SorterFileEntry has no id) */
export type SorterFileEntry = Omit<FileEntryBase, "id"> & {
  size: number;
  /** [start, end) byte ranges of detected noise substrings within the file name */
  noiseRanges: [number, number][];
};

/** Individual file move operation */
export type SortOperation = {
  fileName: string;
  sourcePath: string;
  destinationFolder: string;
  reason: string;
  isNewFolder: boolean;
  isManualGroup: boolean;
};

/** Node in the sort preview tree */
export type SortTreeNode = {
  name: string;
  path: string;
  isDir: boolean;
  children?: SortTreeNode[];

  // optional overlay from preview
  operation?: SortOperation;
  isNew?: boolean;
  isManualGroup?: boolean;
  noiseRanges?: [number, number][];
};

/** State for the File Sorter */
export type FileSorterState = {
  currentPath: string | null;
  files: SorterFileEntry[];
  similarityThreshold: number;
  preview: SortOperation[];

  stats: {
    filesToMove: number;
    foldersToCreate: number;
    totalFoldersAffected: number;
    totalSizeToMove: number;
  };

  hasRestorePoint: boolean;
  excludedPaths: Set<string>;
  forcedTargets: Map<string, string>;
  manualGroupNames: string[];
};

/** Sorter-specific settings (noise pattern list used to strip filename noise before matching) */
export type FileSorterSettings = {
  noisePatterns: string[];
  caseSensitive: boolean;
  autoGroupSimilar: boolean;
  substringMatch: boolean;
};
