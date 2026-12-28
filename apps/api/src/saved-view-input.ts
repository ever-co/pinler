import { BadRequestException } from '@nestjs/common';
import { Transform } from 'class-transformer';
import { IsBoolean, IsIn, IsInt, IsObject, IsString, Length, Min, ValidateIf } from 'class-validator';

export const reportNames = ['answer-cohorts', 'audit-history'] as const;
export type ReportName = (typeof reportNames)[number];
type Filters = Record<string, string | number>;
const optional = (_: unknown, value: unknown) => value !== undefined;
const trimName = ({ value }: { value: unknown }) => (typeof value === 'string' ? value.trim() : value);
export class CreateViewDto {
  @Transform(trimName) @IsString() @Length(1, 120) name!: string;
  @IsIn(reportNames) report!: ReportName;
  @IsObject() filters!: Record<string, unknown>;
}
export class UpdateViewDto {
  @IsInt() @Min(1) revision!: number;
  @ValidateIf(optional) @Transform(trimName) @IsString() @Length(1, 120) name?: string;
  @ValidateIf(optional) @IsIn(reportNames) report?: ReportName;
  @ValidateIf(optional) @IsObject() filters?: Record<string, unknown>;
  @ValidateIf(optional) @IsBoolean() archived?: boolean;
}
const answerDates = ['baselineFrom', 'baselineTo', 'currentFrom', 'currentTo'] as const;
function date(value: unknown) {
  if (typeof value !== 'string' || !/^(?!0000)\d{4}-\d{2}-\d{2}$/.test(value))
    throw new BadRequestException('Choose a valid UTC calendar date.');
  const time = new Date(value + 'T00:00:00Z');
  if (!Number.isFinite(time.getTime()) || time.toISOString().slice(0, 10) !== value)
    throw new BadRequestException('Choose a valid UTC calendar date.');
  return value;
}
export function reportFilters(report: ReportName, input: Record<string, unknown>): Filters {
  const allowed = new Set<string>(
    report === 'answer-cohorts' ? answerDates : ['from', 'to', 'baselineId', 'currentId']
  );
  allowed.add('offset');
  for (const key of Object.keys(input))
    if (!allowed.has(key)) throw new BadRequestException('Unsupported filter for this report.');
  const result: Filters = {};
  if (input.offset !== undefined) {
    if (
      typeof input.offset !== 'number' ||
      !Number.isSafeInteger(input.offset) ||
      input.offset < 0 ||
      input.offset > 2147483647
    )
      throw new BadRequestException('Invalid report offset.');
    result.offset = input.offset;
  }
  if (report === 'answer-cohorts') {
    for (const key of answerDates) result[key] = date(input[key]);
    for (const [start, end] of [
      [result.baselineFrom, result.baselineTo],
      [result.currentFrom, result.currentTo]
    ]) {
      const span = Date.parse(String(end)) - Date.parse(String(start));
      if (span < 0 || span >= 365 * 86400000)
        throw new BadRequestException('Each window must contain 1–365 UTC dates.');
    }
    if (result.baselineTo >= result.currentFrom)
      throw new BadRequestException('The baseline must end before the current window starts.');
  } else {
    for (const key of ['from', 'to']) if (input[key] !== undefined) result[key] = date(input[key]);
    if (result.from && result.to && result.from > result.to)
      throw new BadRequestException('The end date must follow or equal the start date.');
    for (const key of ['baselineId', 'currentId']) {
      const id = input[key];
      if (id === undefined) continue;
      if (typeof id !== 'string' || !/^[a-f\d]{8}-[a-f\d]{4}-[a-f\d]{4}-[a-f\d]{4}-[a-f\d]{12}$/i.test(id))
        throw new BadRequestException('Invalid audit run ID.');
      result[key] = id.toLowerCase();
    }
  }
  return result;
}
