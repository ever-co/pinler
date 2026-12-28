import { Body, Controller, Get, HttpCode, Inject, Param, ParseUUIDPipe, Post, Put, Query, UseGuards } from '@nestjs/common';
import { AccountRequired, Tenant, TenantGuard } from './access.js';
import { BuyerQuestionsService, citedPageDays, citedPageOwner } from './buyer-questions.service.js';
import { demoMessages, DemoUnavailable } from './demo.js';
import { BuyerQuestionsDto, SuggestBuyerQuestionsDto, TrackBuyerQuestionsDto, validate } from './dto.js';
import { pageFrom } from './research.service.js';

@Controller('v1/projects/:id')
@UseGuards(TenantGuard)
export class BuyerQuestionsController {
  constructor(@Inject(BuyerQuestionsService) private readonly questions: BuyerQuestionsService) {}

  @Get('buyer-questions')
  read(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.questions.read(tenant, id);
  }

  @Put('buyer-questions')
  save(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(BuyerQuestionsDto)) input: BuyerQuestionsDto) {
    return this.questions.save(tenant, id, input);
  }

  @Post('buyer-questions/suggestions') @HttpCode(200)
  suggest(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(SuggestBuyerQuestionsDto)) input: SuggestBuyerQuestionsDto) {
    return this.questions.suggest(tenant, id, input);
  }

  @AccountRequired('schedule recurring research')
  @Post('buyer-questions/track') @HttpCode(200)
  track(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(TrackBuyerQuestionsDto)) input: TrackBuyerQuestionsDto) {
    return this.questions.track(tenant, id, input);
  }

  @Get('cited-pages')
  pages(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('days') days?: string,
    @Query('owner') owner?: string, @Query('limit') limit?: string, @Query('offset') offset?: string) {
    return this.questions.citedPages(tenant, id, citedPageDays(days), citedPageOwner(owner), pageFrom(limit, offset));
  }

  @DemoUnavailable(demoMessages.outside)
  @Post('cited-pages/:pageId/check') @HttpCode(200)
  check(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Param('pageId') pageId: string) {
    return this.questions.checkPage(tenant, id, pageId);
  }
}
