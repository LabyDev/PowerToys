import { useState } from "react";
import {
  ActionIcon,
  Badge,
  Group,
  Stack,
  Text,
  Textarea,
  TextInput,
  Title,
} from "@mantine/core";
import {
  ClipboardTextIcon,
  PlusIcon,
  UploadIcon,
  XIcon,
} from "@phosphor-icons/react";
import { useTranslation } from "react-i18next";
import {
  addManualGroup,
  addManualGroups,
  removeManualGroup,
} from "../../core/api/fileSorterApi";

interface ManualGroupsProps {
  groupNames: string[];
  disabled: boolean;
  replanPreview: () => Promise<void>;
}

const ManualGroups = ({
  groupNames,
  disabled,
  replanPreview,
}: ManualGroupsProps) => {
  const { t } = useTranslation();
  const [value, setValue] = useState("");
  const [bulkValue, setBulkValue] = useState("");
  const [showBulkImport, setShowBulkImport] = useState(false);

  const handleAdd = async () => {
    const name = value.trim();
    if (!name) return;
    setValue("");
    await addManualGroup(name);
    await replanPreview();
  };

  const handleRemove = async (name: string) => {
    await removeManualGroup(name);
    await replanPreview();
  };

  const handleCopyAll = () => {
    navigator.clipboard.writeText(groupNames.join("\n"));
  };

  const handleBulkImport = async () => {
    const names = bulkValue
      .split(/\r?\n/)
      .map((n) => n.trim())
      .filter(Boolean);
    if (names.length === 0) return;
    setBulkValue("");
    setShowBulkImport(false);
    await addManualGroups(names);
    await replanPreview();
  };

  return (
    <Stack gap="xs">
      <Group justify="space-between" wrap="nowrap">
        <Title order={6}>{t("fileSorter.manualGroups.title")}</Title>
        <Group gap={4} wrap="nowrap">
          <ActionIcon
            variant="subtle"
            size="sm"
            onClick={handleCopyAll}
            disabled={groupNames.length === 0}
            title={t("fileSorter.manualGroups.copyAllTooltip")}
          >
            <ClipboardTextIcon size={14} />
          </ActionIcon>
          <ActionIcon
            variant="subtle"
            size="sm"
            onClick={() => setShowBulkImport((v) => !v)}
            disabled={disabled}
            title={t("fileSorter.manualGroups.bulkImportTooltip")}
          >
            <UploadIcon size={14} />
          </ActionIcon>
        </Group>
      </Group>
      <Text size="xs" c="dimmed">
        {t("fileSorter.manualGroups.description")}
      </Text>
      {showBulkImport && (
        <Stack gap={4}>
          <Textarea
            placeholder={t("fileSorter.manualGroups.bulkImportPlaceholder")}
            value={bulkValue}
            onChange={(e) => setBulkValue(e.currentTarget.value)}
            autosize
            minRows={3}
            maxRows={8}
            size="xs"
          />
          <ActionIcon
            variant="light"
            onClick={handleBulkImport}
            disabled={!bulkValue.trim()}
            style={{ alignSelf: "flex-end" }}
          >
            <PlusIcon size={16} />
          </ActionIcon>
        </Stack>
      )}
      <Group gap={4} wrap="nowrap">
        <TextInput
          placeholder={t("fileSorter.manualGroups.inputPlaceholder")}
          value={value}
          onChange={(e) => setValue(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") handleAdd();
          }}
          disabled={disabled}
          style={{ flex: 1 }}
          size="xs"
        />
        <ActionIcon
          variant="light"
          onClick={handleAdd}
          disabled={disabled || !value.trim()}
        >
          <PlusIcon size={16} />
        </ActionIcon>
      </Group>
      {groupNames.length > 0 ? (
        <Group gap={4}>
          {groupNames.map((name) => (
            <Badge
              key={name}
              variant="light"
              color="grape"
              rightSection={
                <ActionIcon
                  size={14}
                  variant="transparent"
                  color="grape"
                  onClick={() => handleRemove(name)}
                  title={t("fileSorter.manualGroups.removeTooltip")}
                >
                  <XIcon size={12} />
                </ActionIcon>
              }
            >
              {name}
            </Badge>
          ))}
        </Group>
      ) : (
        <Text size="xs" c="dimmed">
          {t("fileSorter.manualGroups.emptyState")}
        </Text>
      )}
    </Stack>
  );
};

export default ManualGroups;
