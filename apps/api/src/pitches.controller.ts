import { BadRequestException, Body, Controller, Get, HttpCode, Inject, Param, ParseUUIDPipe, Patch, Post, Put, Query,
  UseGuards } from '@nestjs/common';
import { Tenant, TenantGuard } from './access.js';
import { demoMessages, DemoUnavailable } from './demo.js';
import { ApprovePitchDto, ApprovePitchesDto, OutreachSenderDto, PitchDraftDto, PitchSentDto, PreparePitchDto, SkipPitchDto, UpdatePitchDto,
  validate, WritePitchDto } from './dto.js';
import { pitchStates } from './pitches.js';
import { PitchesService, PitchWriter } from './pitches.service.js';
import { pageFrom } from './research.service.js';

const uuidPattern = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

function pitchState(value?: string) {
  if (value === undefined) return null;
  const state = pitchStates.find(item => item === value);
  if (!state) throw new BadRequestException('Give state as draft, approved, sent or skipped.');
  return state;
}

function prospectFilter(value?: string) {
  if (value === undefined) return null;
  if (!uuidPattern.test(value)) throw new BadRequestException('Give prospectId as the id of a prospect.');
  return value;
}

@Controller('v1/projects/:id')
@UseGuards(TenantGuard)
export class PitchesController {
  constructor(@Inject(PitchesService) private readonly pitches: PitchesService,
    @Inject(PitchWriter) private readonly worker: PitchWriter) {}

  @Get('prospects/:prospectId/contacts')
  contacts(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('prospectId', ParseUUIDPipe) prospectId: string) {
    return this.pitches.contacts(tenant, id, prospectId);
  }

  @DemoUnavailable(demoMessages.outside)
  @Post('prospects/:prospectId/contacts/refresh') @HttpCode(200)
  refreshContacts(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('prospectId', ParseUUIDPipe) prospectId: string) {
    return this.pitches.refreshContacts(tenant, id, prospectId);
  }

  @Get('outreach/sender')
  sender(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.pitches.sender(tenant, id);
  }

  @Put('outreach/sender')
  saveSender(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(OutreachSenderDto)) input: OutreachSenderDto) {
    return this.pitches.saveSender(tenant, id, input);
  }

  @Get('pitches')
  list(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('state') state?: string,
    @Query('prospectId') prospectId?: string, @Query('limit') limit?: string, @Query('offset') offset?: string) {
    const filters = { state: pitchState(state), prospectId: prospectFilter(prospectId) };
    return this.pitches.list(tenant, id, filters, pageFrom(limit, offset));
  }

  @DemoUnavailable(demoMessages.outside)
  @Post('pitches') @HttpCode(200)
  prepare(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(PreparePitchDto)) input: PreparePitchDto) {
    return this.pitches.prepare(tenant, id, input);
  }

  @Post('pitches/approve') @HttpCode(200)
  approveMany(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(ApprovePitchesDto)) input: ApprovePitchesDto) {
    return this.pitches.approveMany(tenant, id, input);
  }

  @Get('pitches/:pitchId')
  get(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('pitchId', ParseUUIDPipe) pitchId: string) {
    return this.pitches.get(tenant, id, pitchId);
  }

  @Patch('pitches/:pitchId')
  update(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('pitchId', ParseUUIDPipe) pitchId: string, @Body(validate(UpdatePitchDto)) input: UpdatePitchDto) {
    return this.pitches.update(tenant, id, pitchId, input);
  }

  @Post('pitches/:pitchId/draft') @HttpCode(200)
  draft(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('pitchId', ParseUUIDPipe) pitchId: string, @Body(validate(PitchDraftDto)) input: PitchDraftDto) {
    return this.pitches.draft(tenant, id, pitchId, input);
  }

  @DemoUnavailable(demoMessages.writing)
  @Post('pitches/:pitchId/write') @HttpCode(202)
  async write(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('pitchId', ParseUUIDPipe) pitchId: string, @Body(validate(WritePitchDto)) input: WritePitchDto) {
    const pitch = await this.pitches.write(tenant, id, pitchId, input);
    void this.worker.wake();
    return pitch;
  }

  @Post('pitches/:pitchId/approve') @HttpCode(200)
  approve(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('pitchId', ParseUUIDPipe) pitchId: string, @Body(validate(ApprovePitchDto)) input: ApprovePitchDto) {
    return this.pitches.approve(tenant, id, pitchId, input);
  }

  @Get('pitches/:pitchId/handoff')
  handoff(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('pitchId', ParseUUIDPipe) pitchId: string) {
    return this.pitches.handoff(tenant, id, pitchId);
  }

  @Post('pitches/:pitchId/sent') @HttpCode(200)
  sent(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('pitchId', ParseUUIDPipe) pitchId: string, @Body(validate(PitchSentDto)) input: PitchSentDto) {
    return this.pitches.sent(tenant, id, pitchId, input);
  }

  @Post('pitches/:pitchId/skip') @HttpCode(200)
  skip(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('pitchId', ParseUUIDPipe) pitchId: string, @Body(validate(SkipPitchDto)) input: SkipPitchDto) {
    return this.pitches.skip(tenant, id, pitchId, input);
  }
}
