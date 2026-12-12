import { useEffect, useState } from "react";
import {
  ActionIcon,
  Badge,
  Group,
  Stack,
  Text,
  TextInput,
  Title,
  Tooltip,
} from "@mantine/core";
import { PlusIcon, XIcon } from "@phosphor-icons/react";
import { useTranslation } from "react-i18next";
import {
  getFileSorterSettings,
  setFileSorterNoisePatterns,
} from "../../core/api/fileSorterApi";

interface NoisePatternsProps {
  disabled: boolean;
  replanPreview: () => Promise<void>;
}

const isValidPattern = (pattern: string) => {
  try {
    new RegExp(pattern);
    return true;
  } catch {
    return false;
  }
};

const NoisePatterns = ({ disabled, replanPreview }: NoisePatternsProps) => {
  const { t } = useTranslation();
  const [patterns, setPatterns] = useState<string[]>([]);
  const [value, setValue] = useState("");

  useEffect(() => {
    getFileSorterSettings()
      .then((s) => setPatterns(s.noisePatterns))
      .catch(console.error);
  }, []);

  const applyPatterns = async (next: string[]) => {
    setPatterns(next);
    await setFileSorterNoisePatterns(next);
    await replanPreview();
  };

  const handleAdd = async () => {
    const pattern = value.trim();
    if (!pattern || !isValidPattern(pattern) || patterns.includes(pattern)) {
      return;
    }
    setValue("");
    await applyPatterns([...patterns, pattern]);
  };

  const handleRemove = async (pattern: string) => {
    await applyPatterns(patterns.filter((p) => p !== pattern));
  };

  const invalid = value.trim().length > 0 && !isValidPattern(value.trim());

  return (
    <Stack gap="xs">
      <Title order={6}>{t("fileSorter.noisePatterns.title")}</Title>
      <Text size="xs" c="dimmed">
        {t("fileSorter.noisePatterns.description")}
      </Text>
      <Group gap={4} wrap="nowrap">
        <TextInput
          placeholder={t("fileSorter.noisePatterns.inputPlaceholder")}
          value={value}
          onChange={(e) => setValue(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") handleAdd();
          }}
          error={
            invalid ? t("fileSorter.noisePatterns.invalidPattern") : undefined
          }
          disabled={disabled}
          style={{ flex: 1 }}
          size="xs"
        />
        <ActionIcon
          variant="light"
          onClick={handleAdd}
          disabled={disabled || !value.trim() || invalid}
        >
          <PlusIcon size={16} />
        </ActionIcon>
      </Group>
      {patterns.length > 0 && (
        <Group gap={4}>
          {patterns.map((pattern) => (
            <Tooltip key={pattern} label={pattern} openDelay={300}>
              <Badge
                variant="light"
                color="teal"
                rightSection={
                  <ActionIcon
                    size={14}
                    variant="transparent"
                    color="teal"
                    onClick={() => handleRemove(pattern)}
                    title={t("fileSorter.noisePatterns.removeTooltip")}
                  >
                    <XIcon size={12} />
                  </ActionIcon>
                }
                style={{ maxWidth: 180 }}
              >
                <Text size="xs" truncate>
                  {pattern}
                </Text>
              </Badge>
            </Tooltip>
          ))}
        </Group>
      )}
    </Stack>
  );
};

export default NoisePatterns;
